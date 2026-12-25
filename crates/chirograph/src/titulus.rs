#![warn(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContentHash(pub [u8; 32]);

impl ContentHash {
    pub fn of(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }

    pub fn from_hex(value: &str) -> Result<Self, ContentReferenceError> {
        parse_lower_hex_32(value)
            .map(Self)
            .ok_or(ContentReferenceError::InvalidBlake3)
    }

    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256NamedInformation([u8; 32]);

impl Sha256NamedInformation {
    pub const PREFIX: &'static str = "ni:///sha-256;";

    pub fn of(bytes: &[u8]) -> Self {
        Self(sha2::Sha256::digest(bytes).into())
    }

    pub fn from_hex(value: &str) -> Result<Self, ContentReferenceError> {
        parse_lower_hex_32(value)
            .map(Self)
            .ok_or(ContentReferenceError::InvalidSha256Hex)
    }

    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn verify(&self, bytes: &[u8]) -> Result<(), ContentReferenceError> {
        (Self::of(bytes) == *self)
            .then_some(())
            .ok_or(ContentReferenceError::Sha256Mismatch)
    }
}

impl fmt::Display for Sha256NamedInformation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(Self::PREFIX)?;
        formatter.write_str(&base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(self.0))
    }
}

impl FromStr for Sha256NamedInformation {
    type Err = ContentReferenceError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let encoded = value
            .strip_prefix(Self::PREFIX)
            .ok_or(ContentReferenceError::InvalidNamedInformation)?;
        if encoded.len() != 43 || encoded.contains('=') {
            return Err(ContentReferenceError::InvalidNamedInformation);
        }
        let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| ContentReferenceError::InvalidNamedInformation)?;
        let digest: [u8; 32] = decoded
            .try_into()
            .map_err(|_| ContentReferenceError::InvalidNamedInformation)?;
        Ok(Self(digest))
    }
}

impl Serialize for Sha256NamedInformation {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Sha256NamedInformation {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableContentRefV1 {
    pub portable_id: Sha256NamedInformation,
    #[serde(with = "blake3_transport_serde")]
    pub transport: ContentHash,
    pub byte_size: u64,
}

impl PortableContentRefV1 {
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            portable_id: Sha256NamedInformation::of(bytes),
            transport: ContentHash::of(bytes),
            byte_size: u64::try_from(bytes.len()).expect("slice length fits u64"),
        }
    }

    pub fn verify_bytes(&self, bytes: &[u8]) -> Result<(), ContentReferenceError> {
        if u64::try_from(bytes.len()).ok() != Some(self.byte_size) {
            return Err(ContentReferenceError::ByteSizeMismatch);
        }
        if ContentHash::of(bytes) != self.transport {
            return Err(ContentReferenceError::Blake3Mismatch);
        }
        self.portable_id.verify(bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentReferenceError {
    InvalidNamedInformation,
    InvalidSha256Hex,
    InvalidBlake3,
    ByteSizeMismatch,
    Blake3Mismatch,
    Sha256Mismatch,
}

impl fmt::Display for ContentReferenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidNamedInformation => {
                "content name is not canonical ni:///sha-256;<base64url>"
            },
            Self::InvalidSha256Hex => "SHA-256 digest is not 64 lowercase hexadecimal characters",
            Self::InvalidBlake3 => {
                "BLAKE3 transport address is not blake3:<64 lowercase hexadecimal characters>"
            },
            Self::ByteSizeMismatch => "content byte length does not match its reference",
            Self::Blake3Mismatch => "content bytes do not match their BLAKE3 transport address",
            Self::Sha256Mismatch => "content bytes do not match their RFC 6920 SHA-256 identity",
        })
    }
}

impl std::error::Error for ContentReferenceError {}

fn parse_lower_hex_32(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    let mut digest = [0u8; 32];
    for (index, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        let hex = std::str::from_utf8(pair).ok()?;
        digest[index] = u8::from_str_radix(hex, 16).ok()?;
    }
    Some(digest)
}

mod blake3_transport_serde {
    use super::{ContentHash, ContentReferenceError};
    use serde::{Deserialize, Serializer};

    pub fn serialize<S>(hash: &ContentHash, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&format!("blake3:{hash}"))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<ContentHash, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        let hex = value
            .strip_prefix("blake3:")
            .ok_or_else(|| serde::de::Error::custom(ContentReferenceError::InvalidBlake3))?;
        ContentHash::from_hex(hex).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionFormV1 {
    pub schema: String,
    pub fields: Vec<ActionFormFieldV1>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionFormFieldV1 {
    pub name: String,
    pub label: String,
    pub description: String,
    #[serde(default = "required_action_form_field")]
    pub required: bool,
    pub choices: Vec<ActionFormChoiceV1>,
}

const fn required_action_form_field() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionFormChoiceV1 {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionFormError {
    NoInputForm,
    EmptyFormSchema,
    SchemaMismatch {
        expected: String,
        form: String,
    },
    EmptyFieldName,
    ReservedFieldName,
    DuplicateField(String),
    EmptyFieldLabel(String),
    EmptyChoices(String),
    EmptyChoiceValue(String),
    EmptyChoiceLabel(String),
    DuplicateChoiceValue {
        field: String,
        value: String,
    },
    MissingField(String),
    UnknownField(String),
    InvalidChoice {
        field: String,
        value: String,
    },
    ValuesNotAnObject,
    Encode(String),
}

impl fmt::Display for ActionFormError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoInputForm => write!(formatter, "action has no advertised input form"),
            Self::EmptyFormSchema => write!(formatter, "action form schema is empty"),
            Self::SchemaMismatch { expected, form } => {
                write!(
                    formatter,
                    "action schema {expected} does not match form schema {form}"
                )
            },
            Self::EmptyFieldName => write!(formatter, "action form field name is empty"),
            Self::ReservedFieldName => {
                write!(formatter, "action form field name schema is reserved")
            },
            Self::DuplicateField(field) => write!(formatter, "action form repeats field {field}"),
            Self::EmptyFieldLabel(field) => {
                write!(formatter, "action form field {field} has no label")
            },
            Self::EmptyChoices(field) => {
                write!(formatter, "action form field {field} has no choices")
            },
            Self::EmptyChoiceValue(field) => {
                write!(
                    formatter,
                    "action form field {field} has an empty choice value"
                )
            },
            Self::EmptyChoiceLabel(field) => {
                write!(
                    formatter,
                    "action form field {field} has an empty choice label"
                )
            },
            Self::DuplicateChoiceValue { field, value } => {
                write!(
                    formatter,
                    "action form field {field} repeats choice value {value}"
                )
            },
            Self::MissingField(field) => write!(formatter, "action form requires field {field}"),
            Self::UnknownField(field) => {
                write!(formatter, "action form does not define field {field}")
            },
            Self::InvalidChoice { field, value } => {
                write!(
                    formatter,
                    "action form field {field} does not offer choice {value}"
                )
            },
            Self::ValuesNotAnObject => write!(formatter, "action form values are not an object"),
            Self::Encode(error) => {
                write!(formatter, "could not encode action form payload: {error}")
            },
        }
    }
}

impl std::error::Error for ActionFormError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardValueV1 {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableCardV1 {
    pub title: String,
    pub values: Vec<CardValueV1>,
    pub badges: Vec<String>,
    pub media: Vec<ContentHash>,
}

#[cfg(test)]
#[path = "titulus/tests.rs"]
mod tests;

#[path = "titulus/forms.rs"]
mod forms;
