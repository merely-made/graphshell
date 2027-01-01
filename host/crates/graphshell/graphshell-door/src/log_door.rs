use muniment::WriteOp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

mod client;
mod held;

pub use client::{LogDoorClient, LogDoorError};
pub use held::{HeldLog, LogTurn, LogUse};
pub use catchment::HomeId;

pub const LOG_CALL_INTENT: &str = "log.call";
pub const LOG_BUSY: &str = "another application is changing this history";
pub const MAX_KEYS: usize = 256;
pub const MAX_PART_BYTES: usize = 64 * 1024;
pub const MAX_BATCH_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum LogOp {
    State,
    Enter,
    Leave,
    Get { keys: Vec<String> },
    List { prefix: String },
    Scan { start: String, end: String },
    Part { offset: u64, bytes: Vec<u8> },
    Apply { len: u64, hash: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogCall {
    pub call: u64,
    pub op: LogOp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum LogAnswer {
    Done,
    Keys { keys: Vec<String> },
    Values { lengths: Vec<Option<u64>> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogReply {
    pub generation: u64,
    pub answer: LogAnswer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "write", rename_all = "kebab-case", deny_unknown_fields)]
enum LogWrite {
    Put { key: String, len: u64 },
    Delete { key: String },
}

pub fn frame<T: Serialize>(header: &T, parts: &[&[u8]]) -> Result<Vec<u8>, String> {
    let header = chirograph::wire::encode(header).map_err(|error| error.to_string())?;
    let len = u32::try_from(header.len()).map_err(|_| "the header is too long".to_string())?;
    let size = 4 + header.len() + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut bytes = Vec::with_capacity(size);
    bytes.extend_from_slice(&len.to_be_bytes());
    bytes.extend_from_slice(&header);
    for part in parts {
        bytes.extend_from_slice(part);
    }
    Ok(bytes)
}

pub fn unframe<T: DeserializeOwned>(bytes: &[u8]) -> Result<(T, &[u8]), String> {
    let short = || "the message is cut short".to_string();
    let (len, rest) = bytes.split_first_chunk::<4>().ok_or_else(short)?;
    let (header, rest) = rest
        .split_at_checked(u32::from_be_bytes(*len) as usize)
        .ok_or_else(short)?;
    let header = chirograph::wire::decode(header).map_err(|error| error.to_string())?;
    Ok((header, rest))
}

fn take<'a>(rest: &mut &'a [u8], len: u64) -> Result<&'a [u8], String> {
    let len = usize::try_from(len).map_err(|_| "a value is too long".to_string())?;
    let (value, after) = rest
        .split_at_checked(len)
        .ok_or_else(|| "a value is cut short".to_string())?;
    *rest = after;
    Ok(value)
}

fn spent(rest: &[u8]) -> Result<(), String> {
    match rest.is_empty() {
        true => Ok(()),
        false => Err("the message has bytes left over".into()),
    }
}

pub fn split_values(
    lengths: &[Option<u64>],
    mut rest: &[u8],
) -> Result<Vec<Option<Vec<u8>>>, String> {
    let values = lengths
        .iter()
        .map(|len| {
            len.map(|len| take(&mut rest, len).map(<[u8]>::to_vec))
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;
    spent(rest)?;
    Ok(values)
}

pub fn encode_writes(writes: &[WriteOp]) -> Result<Vec<u8>, String> {
    let mut header = Vec::with_capacity(writes.len());
    let mut values: Vec<&[u8]> = Vec::new();
    for write in writes {
        header.push(match write {
            WriteOp::Put { key, value } => {
                values.push(value);
                LogWrite::Put {
                    key: key.clone(),
                    len: value.len() as u64,
                }
            },
            WriteOp::Delete { key } => LogWrite::Delete { key: key.clone() },
        });
    }
    frame(&header, &values)
}

pub fn decode_writes(bytes: &[u8]) -> Result<Vec<WriteOp>, String> {
    let (header, mut rest) = unframe::<Vec<LogWrite>>(bytes)?;
    let writes = header
        .into_iter()
        .map(|write| {
            Ok(match write {
                LogWrite::Put { key, len } => WriteOp::Put {
                    key,
                    value: take(&mut rest, len)?.to_vec(),
                },
                LogWrite::Delete { key } => WriteOp::Delete { key },
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    spent(rest)?;
    Ok(writes)
}

#[cfg(test)]
mod tests;
