use std::fmt;

use cbor_core::{DecodeOptions, Value, serde::DeserializeError};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    Malformed(String),
    Value(String),
    Truncated(usize),
    TooLarge(usize),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(e) => write!(f, "malformed CBOR item: {e}"),
            Self::Value(e) => write!(f, "unexpected CBOR value: {e}"),
            Self::Truncated(n) => write!(f, "the stream ended {n} bytes into an item"),
            Self::TooLarge(most) => write!(f, "an item is larger than {most} bytes"),
        }
    }
}

impl std::error::Error for WireError {}

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, WireError> {
    Value::serialized(value)
        .map(|value| value.encode())
        .map_err(|error| WireError::Value(error.to_string()))
}

/// Read one strict CBOR item. A visitor can see a prefix before a later
/// byte error is found. Only a successful return validates the whole item.
///
/// # Errors
///
/// Invalid bytes give [`WireError::Malformed`] even if the type rejects
/// an earlier field. [`WireError::Value`] means the CBOR itself was valid.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, WireError> {
    DecodeOptions::new()
        .deserialize_classified(bytes)
        .map_err(|error| match error {
            DeserializeError::Decode(error) => WireError::Malformed(error.to_string()),
            DeserializeError::Value(error) => WireError::Value(error.to_string()),
        })
}

#[derive(Debug)]
pub struct ItemAssembler {
    buffer: Vec<u8>,
    scanned: usize,
    owed: u64,
    most: usize,
}

impl Default for ItemAssembler {
    fn default() -> Self {
        Self::limited(usize::MAX)
    }
}

impl ItemAssembler {
    pub fn limited(most: usize) -> Self {
        Self {
            buffer: Vec::new(),
            scanned: 0,
            owed: 0,
            most,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    pub fn next_item(&mut self) -> Result<Option<Vec<u8>>, WireError> {
        if self.owed == 0 && self.scanned == 0 {
            if self.buffer.is_empty() {
                return Ok(None);
            }
            self.owed = 1;
        }
        while self.owed > 0 {
            let left = self.most.saturating_sub(self.scanned);
            let Some((head, children)) = head(&self.buffer[self.scanned..], left)
                .map_err(|error| self.sized(error))?
            else {
                return Ok(None);
            };
            self.scanned += head;
            self.owed = (self.owed - 1)
                .checked_add(children)
                .filter(|owed| *owed <= self.most.saturating_sub(self.scanned) as u64)
                .ok_or(WireError::TooLarge(self.most))?;
        }
        let item = self.buffer.drain(..self.scanned).collect();
        self.scanned = 0;
        Ok(Some(item))
    }

    fn sized(&self, error: WireError) -> WireError {
        match error {
            WireError::TooLarge(_) => WireError::TooLarge(self.most),
            other => other,
        }
    }

    pub fn finish(&self) -> Result<(), WireError> {
        match self.buffer.len() {
            0 => Ok(()),
            n => Err(WireError::Truncated(n)),
        }
    }
}

fn head(bytes: &[u8], left: usize) -> Result<Option<(usize, u64)>, WireError> {
    let Some(&first) = bytes.first() else {
        return Ok(None);
    };
    let (major, info) = (first >> 5, first & 0x1f);
    let width = match info {
        0..=23 => 0,
        24 => 1,
        25 => 2,
        26 => 4,
        27 => 8,
        _ => {
            return Err(WireError::Malformed(format!(
                "head 0x{first:02x} is indefinite or reserved"
            )));
        },
    };
    if bytes.len() < 1 + width {
        return Ok(None);
    }
    let argument = if width == 0 {
        u64::from(info)
    } else {
        bytes[1..=width]
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte))
    };
    let head = 1 + width;
    if head > left {
        return Err(WireError::TooLarge(left));
    }
    Ok(match major {
        0 | 1 | 7 => Some((head, 0)),
        2 | 3 => {
            let end = usize::try_from(argument)
                .ok()
                .and_then(|length| head.checked_add(length))
                .filter(|end| *end <= left)
                .ok_or(WireError::TooLarge(left))?;
            (bytes.len() >= end).then_some((end, 0))
        },
        4 => Some((head, argument)),
        5 => Some((
            head,
            argument
                .checked_mul(2)
                .ok_or_else(|| WireError::Malformed("a map longer than memory".into()))?,
        )),
        _ => Some((head, 1)),
    })
}

pub fn invalid(error: WireError) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, error)
}

pub struct ItemReader<R> {
    reader: R,
    items: ItemAssembler,
}

impl<R: std::io::Read> ItemReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            items: ItemAssembler::default(),
        }
    }

    pub fn next_item(&mut self) -> std::io::Result<Option<Vec<u8>>> {
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            if let Some(item) = self.items.next_item().map_err(invalid)? {
                return Ok(Some(item));
            }
            let read = self.reader.read(&mut chunk)?;
            if read == 0 {
                self.items.finish().map_err(invalid)?;
                return Ok(None);
            }
            self.items.push(&chunk[..read]);
        }
    }

    pub fn next<T: DeserializeOwned>(&mut self) -> std::io::Result<Option<Result<T, WireError>>> {
        Ok(self.next_item()?.map(|item| decode(&item)))
    }
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
