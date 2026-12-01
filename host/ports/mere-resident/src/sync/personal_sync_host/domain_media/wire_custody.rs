// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! A binary envelope for takes and operation payloads. The installed custodian
//! authenticates bounded frames. Both the original and optional vault layers
//! keep ciphertext as bytes, including for multi-megabyte audio.

use eidetic::{Hash, SealedBlobRef};
use p2panda_core::cbor::{decode_cbor_strict, encode_cbor};
use pandect::SharedSealer;
use uuid::Uuid;

const FORMAT: &[u8] = b"mere/custody-body/v1\0";
const FRAME: usize = 256 * 1024;

#[derive(Clone)]
pub(crate) struct WireCustody(pub SharedSealer);

/// A part cannot be moved between keys, records, positions, or record lengths.
fn binding(scope: &str, id: &[u8], total: u64, offset: u64) -> Vec<u8> {
    [
        FORMAT,
        Hash::of(scope.as_bytes()).as_bytes(),
        id,
        &total.to_be_bytes(),
        &offset.to_be_bytes(),
    ]
    .concat()
}

impl WireCustody {
    pub fn seal(&self, scope: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let id = Uuid::new_v4();
        let total = bytes.len() as u64;
        let mut out = [FORMAT, id.as_bytes(), &total.to_be_bytes()].concat();
        // Even an empty body carries one authenticated frame.
        let mut offset = 0usize;
        loop {
            let end = offset.saturating_add(FRAME).min(bytes.len());
            let mut frame = binding(scope, id.as_bytes(), total, offset as u64);
            frame.extend_from_slice(&bytes[offset..end]);
            let hash = Hash::of(&frame);
            let (wire, marker) = self.0.seal(&hash, &frame).map_err(|e| e.to_string())?;
            let metadata = encode_cbor(&(hash, marker)).map_err(|e| e.to_string())?;
            for part in [&metadata, &wire] {
                let len = u32::try_from(part.len()).map_err(|e| e.to_string())?;
                out.extend_from_slice(&len.to_be_bytes());
                out.extend_from_slice(part);
            }
            offset = end;
            if offset == bytes.len() {
                return Ok(out);
            }
        }
    }
    pub fn unseal(&self, scope: &str, wire: &[u8]) -> Result<Vec<u8>, String> {
        let mut rest = wire
            .strip_prefix(FORMAT)
            .ok_or("unknown domain custody format")?;
        let id = take(&mut rest, 16)?;
        let total = u64::from_be_bytes(take(&mut rest, 8)?.try_into().unwrap());
        // Never reserve a buffer from an unauthenticated length.
        let mut out = Vec::new();
        loop {
            let (hash, marker): (Hash, SealedBlobRef) =
                decode_cbor_strict(part(&mut rest)?).map_err(|e| e.to_string())?;
            let frame = self
                .0
                .unseal(&hash, &marker, part(&mut rest)?)
                .map_err(|e| e.to_string())?;
            let offset = out.len() as u64;
            let prefix = binding(scope, id, total, offset);
            let clear = frame
                .strip_prefix(prefix.as_slice())
                .ok_or("domain custody frame binding differs")?;
            if Hash::of(&frame) != hash || clear.len() as u64 != (total - offset).min(FRAME as u64)
            {
                return Err("invalid domain custody frame".into());
            }
            out.extend_from_slice(clear);
            if out.len() as u64 == total {
                if !rest.is_empty() {
                    return Err("trailing domain custody frames".into());
                }
                return Ok(out);
            }
        }
    }
}

fn take<'a>(rest: &mut &'a [u8], count: usize) -> Result<&'a [u8], String> {
    let (data, tail) = rest
        .split_at_checked(count)
        .ok_or("truncated domain custody frame")?;
    *rest = tail;
    Ok(data)
}
fn part<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8], String> {
    let len = u32::from_be_bytes(take(rest, 4)?.try_into().unwrap());
    take(rest, len as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_bodies_bind_custody_scope_order_and_length() {
        let keys = crate::reservoir_custody::ReservoirCustody::fixture(
            crate::resident_mere::fixture::persona(77),
        );
        let codec = WireCustody((keys.for_lane)("test-media".into()).sealer);
        let payload = vec![0x77; FRAME + 81];
        let wire = codec.seal("music/take", &payload).unwrap();
        assert!(wire.len() < payload.len() + 2048);
        assert_eq!(codec.unseal("music/take", &wire).unwrap(), payload);
        assert!(codec.unseal("other/take", &wire).is_err());
        assert!(codec.unseal("music/take", &wire[..wire.len() - 1]).is_err());
        let second = codec.seal("music/take", &payload).unwrap();
        let mut tail = &wire[FORMAT.len() + 16 + 8..];
        part(&mut tail).unwrap();
        part(&mut tail).unwrap();
        let mut splice = wire[..wire.len() - tail.len()].to_vec();
        let mut other = &second[FORMAT.len() + 16 + 8..];
        part(&mut other).unwrap();
        part(&mut other).unwrap();
        splice.extend_from_slice(other);
        assert!(codec.unseal("music/take", &splice).is_err());
        let empty = codec.seal("music/take", &[]).unwrap();
        assert!(codec.unseal("music/take", &empty).unwrap().is_empty());
    }
}
