//! D19, D24 and D36. A contact is anchored on a verified key, not a
//! display name. The reader never needs the owner's other device entries.
use gaz::{Contact, KeyProof, ProofMethod, TypedKey};
use insigne::document::root::SignedRoot;

use super::Permission;

const ROOT: &str = "insigne/signed-root/v1";

impl Permission {
    pub(super) fn checked_root(&self) -> Result<Option<SignedRoot>, String> {
        let Some(text) = &self.signed_root else {
            return Ok(None);
        };
        let statement = SignedRoot::parse(text).map_err(|_| "invalid signing root")?;
        if statement.record().root() != &self.signing_root() {
            return Err("that signing root belongs to someone else".into());
        }
        Ok(Some(statement))
    }

    pub fn persona(&self) -> Result<[u8; 32], String> {
        self.check()?;
        Ok(self
            .checked_root()?
            .map_or_else(|| self.signing_root(), |signed| *signed.record().persona()))
    }

    /// Record only verified proofs, preserving an existing petname. Never let a
    /// replay move a contact's current signing root back to an earlier one.
    pub fn contact(&self, known: Option<Contact>) -> Result<Contact, String> {
        self.check()?;
        self.apply_contact(known)
    }

    /// Only the signed public chain and display label cross the native bridge.
    /// Neither the reader's secret nor the owner's network addresses are needed.
    pub fn contact_proof(&self) -> Result<String, String> {
        self.check()?;
        let mut proof = self.clone();
        proof.relays.clear();
        serde_json::to_string(&proof).map_err(|e| e.to_string())
    }

    /// Recheck at the receiving end. This proof cannot be opened as a permission.
    pub fn receive_contact(bytes: &[u8], known: Option<Contact>) -> Result<Contact, String> {
        let proof: Self = super::parse(bytes, "contact proof")?;
        if !proof.relays.is_empty() {
            return Err("a contact proof must omit network addresses".into());
        }
        proof.check_proof()?;
        proof.apply_contact(known)
    }

    fn apply_contact(&self, known: Option<Contact>) -> Result<Contact, String> {
        let named = self.checked_root()?.map_or_else(
            || self.signing_root(), |signed| *signed.record().persona(),
        );
        let anchor = TypedKey::ed25519(named);
        let root = TypedKey::ed25519(self.signing_root());
        let mut contact = known.unwrap_or_else(|| Contact::new(&self.from, anchor.clone()));
        if contact.anchor().as_key() != Some(&anchor) {
            return Err("different friend".into());
        }
        if let Some(signed) = self.checked_root()? {
            if let Some(KeyProof::Other { format, bytes, .. }) = contact
                .root_line()
                .last()
                .and_then(|key| key.proof.as_ref())
                && format == ROOT
            {
                let text = std::str::from_utf8(bytes).map_err(|_| "damaged contact")?;
                let previous =
                    SignedRoot::parse(text).map_err(|_| "invalid previous signing root")?;
                if !signed.replaces(&previous).map_err(|e| e.to_string())?
                    && contact.root() != Some(&root)
                {
                    return Err("the contact has a newer signing root".into());
                }
            }
            let proof = KeyProof::Other {
                method: ProofMethod::Signature,
                format: ROOT.into(),
                bytes: signed.to_string().into_bytes(),
            };
            contact
                .rotate_to(root.clone(), Some(proof))
                .map_err(|e| e.to_string())?;
        }
        if contact.root() != Some(&root) {
            return Err("that file does not name the current signing root".into());
        }
        if let Some(machine) = &self.machine {
            contact
                .attest(
                    TypedKey::ed25519(machine.certificate.subject),
                    super::ALPN,
                    root,
                    Some(KeyProof::Delegation(Box::new(machine.clone()))),
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(contact)
    }
}

#[cfg(test)]
mod tests;
