//! A reader asks with a file holding its public key. The friend answers with a signed
//! permission for one action, and the reader sends that permission's id with each read.

use insigne::delegation::{
    CapabilityScope, DelegationCertificate, DelegationParent, SignedDelegationCertificate,
};
use serde::{Deserialize, Serialize};

mod contacts;

pub const VERSION: u16 = 1;
pub const DOMAIN: &str = "mere.graphshell";
pub const PATH: &str = "/gemini";
pub const ACTION: &str = "fetch";
pub const ALPN: &str = "mere/friend-reads/v1";
pub const MAX_FILE_BYTES: usize = 64 * 1024;
pub const MAX_REQUEST_BYTES: usize = 4 * 1024;
pub const MAX_NAME_CHARS: usize = 80;
pub const ID_BYTES: usize = 32;
const READ: u8 = 0;
const UNREAD: u8 = 1;

/// The network id Djinn salts this protocol's name with.
#[must_use]
pub fn network() -> [u8; 32] {
    *blake3::hash(ALPN.as_bytes()).as_bytes()
}

/// The protocol name as it is sent between the two computers.
#[must_use]
pub fn wire_alpn() -> Vec<u8> {
    let salted = [ALPN.as_bytes(), &network()].concat();
    blake3::hash(&salted).as_bytes().to_vec()
}

/// One action, on one computer.
#[must_use]
pub fn scope(owner: &[u8; 32], computer: &[u8; 32]) -> CapabilityScope {
    let resource = blake3::hash(&[ALPN.as_bytes(), owner, computer].concat());
    CapabilityScope {
        domain: DOMAIN.into(),
        resource: resource.as_bytes().to_vec(),
        path_prefix: PATH.into(),
        actions: [ACTION.into()].into_iter().collect(),
    }
}

fn name(text: &str) -> Result<(), String> {
    if text.trim().is_empty()
        || text.chars().count() > MAX_NAME_CHARS
        || text.chars().any(char::is_control)
    {
        return Err(format!(
            "a name needs 1 to {MAX_NAME_CHARS} ordinary characters"
        ));
    }
    Ok(())
}

fn parse<T: serde::de::DeserializeOwned>(file: &[u8], what: &str) -> Result<T, String> {
    if file.len() > MAX_FILE_BYTES {
        return Err(format!("that file is too large to be {what}"));
    }
    serde_json::from_slice(file).map_err(|_| format!("that file is not {what}"))
}

/// The file a reader gives a friend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asking {
    pub reading_request: u16,
    pub name: String,
    pub key: [u8; 32],
}

impl Asking {
    pub fn new(name: &str, key: [u8; 32]) -> Result<Self, String> {
        let asking = Self {
            reading_request: VERSION,
            name: name.trim().into(),
            key,
        };
        asking.check()?;
        Ok(asking)
    }

    pub fn to_file(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|error| error.to_string())
    }

    fn check(&self) -> Result<(), String> {
        if self.reading_request != VERSION {
            return Err("that request was made by another version".into());
        }
        name(&self.name)
    }

    pub fn open(file: &[u8]) -> Result<Self, String> {
        let asking: Self = parse(file, "a reading request")?;
        asking.check()?;
        Ok(asking)
    }
}

/// The file a friend gives back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub reading_permission: u16,
    pub from: String,
    pub computer: [u8; 32],
    pub relays: Vec<String>,
    pub grant: SignedDelegationCertificate,
    /// The current signing root vouching for just this machine (D19).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<SignedDelegationCertificate>,
    /// The persona vouching for its signing root, never the full device list (D36).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_root: Option<String>,
}

impl Permission {
    /// Checks everything except the end date and who holds it.
    pub fn check(&self) -> Result<(), String> {
        if self.relays.is_empty() {
            return Err("that permission names no relay to reach the computer through".into());
        }
        self.check_proof()
    }

    fn check_proof(&self) -> Result<(), String> {
        if self.reading_permission != VERSION {
            return Err("that permission was made by another version".into());
        }
        name(&self.from)?;
        let certificate = &self.grant.certificate;
        self.grant
            .check()
            .map_err(|_| "that permission's signature does not match")?;
        let root = self.signing_root();
        self.checked_root()?;
        if let Some(machine) = &self.machine {
            check_machine(machine, &root, &certificate.issuer, &self.computer)?;
            if !certificate.attenuates(&machine.certificate) {
                return Err("that permission is outside its machine's grant".into());
            }
        } else if certificate.parent != DelegationParent::Root(root) {
            return Err("that permission is missing its machine's certificate".into());
        }
        if certificate.remaining_delegation_depth != 0
            || certificate.expires_at_ms.is_none()
            || certificate.scope != scope(&root, &self.computer)
        {
            return Err("that permission is not for reading Gemini pages".into());
        }
        Ok(())
    }

    pub fn open(file: &[u8]) -> Result<Self, String> {
        let permission: Self = parse(file, "a reading permission")?;
        permission.check()?;
        Ok(permission)
    }

    pub fn held_by(&self, reader: &[u8; 32], now_ms: u64) -> Result<(), String> {
        self.check()?;
        if self.certificate().subject != *reader {
            return Err("that permission was made for another browser".into());
        }
        if !self.certificate().covers(PATH, ACTION, now_ms)
            || self.machine.as_ref().is_some_and(|parent| !parent.certificate.covers(PATH, ACTION, now_ms))
        {
            return Err("that permission has ended".into());
        }
        Ok(())
    }

    #[must_use]
    pub fn signing_root(&self) -> [u8; 32] {
        self.machine.as_ref().unwrap_or(&self.grant).certificate.issuer
    }

    #[must_use]
    pub fn certificate(&self) -> &DelegationCertificate {
        &self.grant.certificate
    }

    #[must_use]
    pub fn id(&self) -> [u8; ID_BYTES] {
        self.certificate().id().0
    }

    #[must_use]
    pub fn ends_at_ms(&self) -> u64 {
        self.certificate().expires_at_ms.unwrap_or_default()
    }
}

/// A parent grant is useful only for this machine's one endpoint and one service.
pub fn check_machine(
    machine: &SignedDelegationCertificate,
    root: &[u8; 32],
    signer: &[u8; 32],
    computer: &[u8; 32],
) -> Result<(), String> {
    machine.check().map_err(|_| "invalid machine signature")?;
    let parent = &machine.certificate;
    if parent.parent != DelegationParent::Root(*root)
        || parent.issuer != *root
        || parent.subject != *signer
        || root == signer
        || parent.remaining_delegation_depth != 1
        || parent.expires_at_ms.is_none()
        || parent.scope != scope(root, computer)
    {
        return Err("wrong machine, endpoint or scope for reading Gemini pages".into());
    }
    Ok(())
}

/// One read: which permission it uses, then the page request.
#[must_use]
pub fn ask(permission: &[u8; ID_BYTES], request: &[u8]) -> Vec<u8> {
    [permission, request].concat()
}

pub fn asked(bytes: &[u8]) -> Result<([u8; ID_BYTES], &[u8]), String> {
    bytes
        .split_first_chunk()
        .map(|(id, request)| (*id, request))
        .ok_or_else(|| "that is not a request".into())
}

#[must_use]
pub fn answer(read: Result<Vec<u8>, String>) -> Vec<u8> {
    match read {
        Ok(page) => [&[READ], page.as_slice()].concat(),
        Err(problem) => [&[UNREAD], problem.as_bytes()].concat(),
    }
}

pub fn answered(bytes: &[u8]) -> Result<Vec<u8>, String> {
    match bytes.split_first() {
        Some((&READ, page)) => Ok(page.to_vec()),
        Some((&UNREAD, problem)) => Err(String::from_utf8_lossy(problem).into_owned()),
        _ => Err("your friend's computer sent an answer this browser does not know".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_keeps_its_name_and_key() {
        let asking = Asking::new(" Ann's laptop ", [7; 32]).unwrap();
        let file = asking.to_file().unwrap().into_bytes();
        let opened = Asking::open(&file).unwrap();
        assert_eq!(
            (opened.name.as_str(), opened.key),
            ("Ann's laptop", [7; 32])
        );
        assert!(Asking::new("", [7; 32]).is_err());
        assert!(Asking::new("two\nlines", [7; 32]).is_err());
        assert!(Permission::open(&file).is_err());
    }

    #[test]
    fn a_read_and_its_answer_come_apart_as_they_were_put_together() {
        let sent = ask(&[3; 32], b"request");
        assert_eq!(asked(&sent).unwrap(), ([3; 32], &b"request"[..]));
        assert!(asked(&[3; 31]).is_err());
        assert_eq!(answered(&answer(Ok(b"page".to_vec()))).unwrap(), b"page");
        assert_eq!(answered(&answer(Err("no".into()))).unwrap_err(), "no");
        assert!(answered(&[]).is_err());
        assert!(answered(&[9]).is_err());
    }
}
