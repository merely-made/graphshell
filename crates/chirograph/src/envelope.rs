use crate::{
    budget::{Limits, Meter},
    vocabulary,
};
use std::fmt;

use cbor_core::{
    DecodeOptions, Value,
    serde::{DeserializeError, from_slice},
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{EngineRevision, ProjectionDiff, ProjectionSnapshot, Revision, SceneEpoch};

pub const ENVELOPE_VERSION: u64 = 1;

pub const ENVELOPE_DOMAIN: &str = "graphshell projection envelope v1";

const VERSION: &str = "version";
const KIND: &str = "kind";
const ENGINE: &str = "engine";
const EPOCH: &str = "epoch";
const REVISION: &str = "revision";
const PAYLOAD: &str = "payload";
const DIGEST: &str = "digest";
const FIELDS: [&str; 7] = [VERSION, KIND, ENGINE, EPOCH, REVISION, PAYLOAD, DIGEST];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvelopeKind {
    Keyframe,
    Diff,
}

impl EnvelopeKind {
    fn name(self) -> &'static str {
        match self {
            Self::Keyframe => "keyframe",
            Self::Diff => "diff",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Keyframe, Self::Diff]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvelopeIdentity {
    pub engine: Option<EngineRevision>,
    pub epoch: SceneEpoch,
    pub revision: Revision,
}

pub trait Enveloped: Serialize + DeserializeOwned {
    const KIND: EnvelopeKind;

    fn identity(&self) -> Result<EnvelopeIdentity, EnvelopeError>;
    #[doc(hidden)]
    fn wire_value(&self) -> Result<Value<'static>, EnvelopeError> {
        value(self)
    }
    #[doc(hidden)]
    fn payload_size(&self) -> Result<usize, EnvelopeError> {
        count(&self.wire_value()?)
    }
    #[doc(hidden)]
    fn decode(bytes: &[u8], _meter: &mut Meter) -> Result<Self, EnvelopeError> {
        strict(bytes)
    }
}

impl Enveloped for ProjectionSnapshot {
    fn payload_size(&self) -> Result<usize, EnvelopeError> {
        vocabulary::frame_size(self)
    }
    fn wire_value(&self) -> Result<Value<'static>, EnvelopeError> {
        vocabulary::encode_frame(self)
    }
    fn decode(bytes: &[u8], meter: &mut Meter) -> Result<Self, EnvelopeError> {
        vocabulary::decode_frame(bytes, meter)
    }

    const KIND: EnvelopeKind = EnvelopeKind::Keyframe;

    fn identity(&self) -> Result<EnvelopeIdentity, EnvelopeError> {
        Ok(EnvelopeIdentity {
            engine: self.scene.engine_revision.clone(),
            epoch: self.scene.epoch,
            revision: self.scene.revision,
        })
    }
}

impl Enveloped for ProjectionDiff {
    fn wire_value(&self) -> Result<Value<'static>, EnvelopeError> {
        vocabulary::encode_diff(self)
    }
    fn decode(bytes: &[u8], meter: &mut Meter) -> Result<Self, EnvelopeError> {
        vocabulary::decode_diff(bytes, meter)
    }

    const KIND: EnvelopeKind = EnvelopeKind::Diff;

    fn identity(&self) -> Result<EnvelopeIdentity, EnvelopeError> {
        match (&self.scene.base_engine, &self.scene.engine_revision) {
            (Some(_), None) => return Err(EnvelopeError::MissingIdentity("engine_revision")),
            (None, Some(_)) => return Err(EnvelopeError::MissingIdentity("base_engine")),
            _ => {},
        }
        Ok(EnvelopeIdentity {
            engine: self.scene.engine_revision.clone(),
            epoch: self.scene.epoch,
            revision: self.scene.revision,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvelopeError {
    NonCanonical(String),
    Malformed(String),
    UnknownVersion(u64),
    Kind(String),
    MissingIdentity(&'static str),
    UnknownField(String),
    DigestMismatch,
    IdentityMismatch,
    Payload(String),
}

impl fmt::Display for EnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonCanonical(e) => write!(f, "envelope is not canonical CBOR: {e}"),
            Self::Malformed(e) => write!(f, "malformed envelope: {e}"),
            Self::UnknownVersion(v) => write!(f, "unknown envelope version {v}"),
            Self::Kind(k) => write!(f, "unexpected envelope kind {k}"),
            Self::MissingIdentity(field) => write!(f, "envelope identity lacks {field}"),
            Self::UnknownField(field) => write!(f, "envelope carries unknown field {field}"),
            Self::DigestMismatch => write!(f, "envelope digest does not match its contents"),
            Self::IdentityMismatch => write!(f, "envelope header disagrees with its payload"),
            Self::Payload(e) => write!(f, "envelope payload: {e}"),
        }
    }
}

impl std::error::Error for EnvelopeError {}

fn decode_error(error: cbor_core::Error) -> EnvelopeError {
    match error {
        cbor_core::Error::NonDeterministic => EnvelopeError::NonCanonical(error.to_string()),
        other => EnvelopeError::Malformed(other.to_string()),
    }
}

pub fn payload_bytes<P: Serialize>(payload: &P) -> Result<Vec<u8>, EnvelopeError> {
    Value::serialized(payload)
        .map(|value| value.encode())
        .map_err(|error| EnvelopeError::Payload(error.to_string()))
}

fn digest_of(unsigned: &Value<'_>) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(ENVELOPE_DOMAIN);
    unsigned
        .write_to(&mut hasher)
        .expect("hashing never fails to write");
    *hasher.finalize().as_bytes()
}

pub(crate) fn value<P: Serialize>(p: &P) -> Result<Value<'static>, EnvelopeError> {
    Value::serialized(p).map_err(|e| EnvelopeError::Payload(e.to_string()))
}

#[derive(Default)]
struct Count(usize);
impl std::io::Write for Count {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .ok_or_else(|| std::io::Error::other("length overflow"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
pub(crate) fn count(v: &Value<'_>) -> Result<usize, EnvelopeError> {
    let mut n = Count::default();
    v.write_to(&mut n)
        .map_err(|e| EnvelopeError::Payload(e.to_string()))?;
    Ok(n.0)
}
/// Count via cbor-core. The empty byte-string head is replaced by the
/// head of the actual length, whose width equals that unsigned integer's.
pub fn sealed_size<P: Enveloped>(payload: &P) -> Result<usize, EnvelopeError> {
    let mut header = unsigned_envelope(payload, Vec::new())?;
    header.insert(DIGEST, Value::from(vec![0u8; 32]));
    let n = payload.payload_size()?;
    let extra = count(&value(&n)?)? - 1;
    count(&header)?
        .checked_add(extra)
        .and_then(|x| x.checked_add(n))
        .ok_or_else(|| EnvelopeError::Payload("length overflow".into()))
}
fn unsigned_envelope<P: Enveloped>(
    payload: &P,
    bytes: Vec<u8>,
) -> Result<Value<'static>, EnvelopeError> {
    let identity = payload.identity()?;
    let engine = Value::serialized(&identity.engine)
        .map_err(|error| EnvelopeError::Payload(error.to_string()))?;
    Ok(Value::map([
        (VERSION, Value::from(ENVELOPE_VERSION)),
        (KIND, Value::from(P::KIND.name())),
        (ENGINE, engine),
        (EPOCH, Value::from(identity.epoch.0)),
        (REVISION, Value::from(identity.revision.0)),
        (PAYLOAD, Value::from(bytes)),
    ]))
}

pub fn seal<P: Enveloped>(payload: &P) -> Result<Vec<u8>, EnvelopeError> {
    let mut envelope = unsigned_envelope(payload, payload.wire_value()?.encode())?;
    let digest = digest_of(&envelope);
    envelope.insert(DIGEST, Value::from(digest.to_vec()));
    Ok(envelope.encode())
}

pub fn open<P: Enveloped>(bytes: &[u8]) -> Result<P, EnvelopeError> {
    Envelope::read(bytes)?.payload()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope<'a> {
    pub kind: EnvelopeKind,
    pub identity: EnvelopeIdentity,
    payload: &'a [u8],
}

impl<'a> Envelope<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Self, EnvelopeError> {
        // Only the header map is materialized. Its payload is a borrowed
        // byte string and stays sealed through the digest check.
        let mut envelope = DecodeOptions::new().decode(bytes).map_err(decode_error)?;
        let map = envelope
            .as_map()
            .map_err(|_| EnvelopeError::Malformed("an envelope is a map".into()))?;
        for key in map.keys() {
            let name = key.as_str().unwrap_or_default();
            if !FIELDS.contains(&name) {
                return Err(EnvelopeError::UnknownField(format!("{key:?}")));
            }
        }
        let version = field(&envelope, VERSION)?
            .to_u64()
            .map_err(|_| EnvelopeError::Malformed("version is not an unsigned integer".into()))?;
        if version != ENVELOPE_VERSION {
            return Err(EnvelopeError::UnknownVersion(version));
        }
        let kind_name = text(field(&envelope, KIND)?, KIND)?;
        let kind = EnvelopeKind::named(kind_name)
            .ok_or_else(|| EnvelopeError::Kind(kind_name.to_string()))?;
        let identity = EnvelopeIdentity {
            engine: engine(identity_field(&envelope, ENGINE)?)?,
            epoch: SceneEpoch(unsigned(identity_field(&envelope, EPOCH)?, EPOCH)?),
            revision: Revision(unsigned(identity_field(&envelope, REVISION)?, REVISION)?),
        };
        let digest = envelope
            .remove(DIGEST)
            .ok_or(EnvelopeError::MissingIdentity(DIGEST))?;
        let Ok(digest) = digest.as_bytes() else {
            return Err(EnvelopeError::Malformed(
                "digest is not a byte string".into(),
            ));
        };
        if digest != digest_of(&envelope) {
            return Err(EnvelopeError::DigestMismatch);
        }
        let payload = match envelope.remove(PAYLOAD) {
            Some(Value::ByteString(std::borrow::Cow::Borrowed(payload))) => payload,
            Some(_) => {
                return Err(EnvelopeError::Malformed(
                    "payload is not a byte string".into(),
                ));
            },
            None => return Err(EnvelopeError::Malformed("payload is absent".into())),
        };
        Ok(Self {
            kind,
            identity,
            payload,
        })
    }

    pub fn payload_bytes(&self) -> &'a [u8] {
        self.payload
    }

    /// Read the typed payload directly from the verified envelope. A
    /// visitor may see unverified fields; publish only the returned value.
    ///
    /// # Errors
    ///
    /// Rejects mismatched kinds, invalid or noncanonical CBOR, a value
    /// incompatible with `P`, or identity different from the header.
    pub fn payload<P: Enveloped>(&self) -> Result<P, EnvelopeError> {
        self.payload_with_limits(Limits::for_input(self.payload.len()))
    }
    pub fn payload_with_limits<P: Enveloped>(&self, limits: Limits) -> Result<P, EnvelopeError> {
        self.payload_metered(&mut Meter::new(self.payload.len(), limits)?)
    }

    pub(crate) fn payload_metered<P: Enveloped>(
        &self,
        meter: &mut Meter,
    ) -> Result<P, EnvelopeError> {
        if self.kind != P::KIND {
            return Err(EnvelopeError::Kind(self.kind.name().to_string()));
        }
        let payload = P::decode(self.payload, meter)?;
        if payload.identity()? != self.identity {
            return Err(EnvelopeError::IdentityMismatch);
        }
        Ok(payload)
    }
}

fn field<'v>(envelope: &'v Value<'_>, name: &'static str) -> Result<&'v Value<'v>, EnvelopeError> {
    envelope
        .get(name)
        .ok_or_else(|| EnvelopeError::Malformed(format!("{name} is absent")))
}

fn identity_field<'v>(
    envelope: &'v Value<'_>,
    name: &'static str,
) -> Result<&'v Value<'v>, EnvelopeError> {
    envelope
        .get(name)
        .ok_or(EnvelopeError::MissingIdentity(name))
}

fn text<'v>(value: &'v Value<'_>, name: &'static str) -> Result<&'v str, EnvelopeError> {
    value
        .as_str()
        .map_err(|_| EnvelopeError::Malformed(format!("{name} is not text")))
}

fn unsigned(value: &Value<'_>, name: &'static str) -> Result<u64, EnvelopeError> {
    value
        .to_u64()
        .map_err(|_| EnvelopeError::Malformed(format!("{name} is not an unsigned integer")))
}

fn engine(value: &Value<'_>) -> Result<Option<EngineRevision>, EnvelopeError> {
    if value.data_type().is_null() {
        return Ok(None);
    }
    let map = value
        .as_map()
        .map_err(|_| EnvelopeError::Malformed("engine is neither a map nor null".into()))?;
    for key in map.keys() {
        if !matches!(key.as_str(), Ok("session" | "cursor" | "digest")) {
            return Err(EnvelopeError::UnknownField(format!("engine {key:?}")));
        }
    }
    let part = |name: &'static str| value.get(name).ok_or(EnvelopeError::MissingIdentity(name));
    Ok(Some(EngineRevision {
        session: text(part("session")?, "session")?.to_string(),
        cursor: unsigned(part("cursor")?, "cursor")?,
        digest: text(part("digest")?, "digest")?.to_string(),
    }))
}

#[path = "envelope_serde.rs"]
mod carried;
pub use carried::{Keyframe, diffs, keyframe};

#[cfg(test)]
#[path = "envelope_tests.rs"]
mod tests;

pub(crate) fn strict<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, EnvelopeError> {
    from_slice(bytes).map_err(|error| match error {
        DeserializeError::Decode(error) => decode_error(error),
        DeserializeError::Value(error) => EnvelopeError::Payload(error.to_string()),
        other => EnvelopeError::Malformed(other.to_string()),
    })
}
