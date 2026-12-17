// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The sealed bytes against RFC 8949 section 4.2.1's core deterministic encoding, read
//! here from the RFC's text rather than through the encoder that wrote them.

use std::path::PathBuf;

/// Read one item and return what follows it, or the rule it breaks.
fn item(bytes: &[u8]) -> Result<&[u8], String> {
    let (&head, rest) = bytes.split_first().ok_or("the input ends early")?;
    let (major, info) = (head >> 5, head & 0x1f);
    let width = match info {
        0..=23 => 0,
        24..=27 => 1usize << (info - 24),
        31 => return Err("an indefinite length".into()),
        _ => return Err(format!("reserved head {head:#x}")),
    };
    let (argument, mut rest) = rest.split_at_checked(width).ok_or("the input ends early")?;
    let argument = argument
        .iter()
        .fold(0u64, |n, &byte| n << 8 | u64::from(byte));
    if major == 7 {
        return float(width, argument).map(|()| rest);
    }
    let least = [0, 24, 0x100, 0x1_0000, 0x1_0000_0000][if width == 0 {
        0
    } else {
        width.ilog2() as usize + 1
    }];
    if argument < least {
        return Err(format!("{argument} in {width} bytes"));
    }
    let count = if width == 0 { u64::from(info) } else { argument };
    match major {
        0 | 1 => Ok(rest),
        2 | 3 => rest
            .split_at_checked(usize::try_from(count).map_err(|e| e.to_string())?)
            .map(|(_, rest)| rest)
            .ok_or_else(|| "the input ends early".into()),
        4 => {
            for _ in 0..count {
                rest = item(rest)?;
            }
            Ok(rest)
        },
        5 => {
            let mut last: &[u8] = &[];
            for _ in 0..count {
                let after = item(rest)?;
                let key = &rest[..rest.len() - after.len()];
                if key <= last {
                    return Err(format!("key {key:x?} after {last:x?}"));
                }
                last = key;
                rest = item(after)?;
            }
            Ok(rest)
        },
        _ => item(rest),
    }
}

/// A float is in the shortest of the three widths that keeps its value.
fn float(width: usize, bits: u64) -> Result<(), String> {
    let shorter = match width {
        8 => {
            let wide = f64::from_bits(bits);
            f64::from(wide as f32).to_bits() == bits
        },
        4 => {
            let bits = bits as u32;
            let (exponent, fraction) = (bits >> 23 & 0xff, bits & 0x7f_ffff);
            match exponent {
                0 => fraction == 0,
                255 | 113..=142 => fraction & 0x1fff == 0,
                // A half's subnormals: the leading one and what is kept fit ten bits.
                103..=112 => (fraction | 0x80_0000) & ((1 << (126 - exponent)) - 1) == 0,
                _ => false,
            }
        },
        _ => false,
    };
    if shorter {
        return Err(format!("{bits:#x} fits fewer than {width} bytes"));
    }
    Ok(())
}

fn whole(bytes: &[u8]) -> Result<(), String> {
    match item(bytes)? {
        [] => Ok(()),
        rest => Err(format!("{} bytes follow", rest.len())),
    }
}

fn unhex(text: &str) -> Vec<u8> {
    let digits: String = text.split_whitespace().collect();
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
        .collect()
}

/// The control: each rule, broken once, and the examples of RFC 8949's appendix A.
#[test]
fn the_reader_knows_the_rules() {
    for good in [
        "1903e8", "f97bff", "fa47c35000", "f90001", "f90400", "fb3ff199999999999a",
        "f97e00", "a201020304", "a26161016162820203",
    ] {
        assert_eq!(whole(&unhex(good)), Ok(()), "{good}");
    }
    for bad in [
        "1817", "190018", "1a000003e8", "1b00000000ffffffff", "5f42010243030405ff",
        "fa3fc00000", "fa33800000", "fb3ff8000000000000", "a203040102", "a201020102", "0000",
    ] {
        assert!(whole(&unhex(bad)).is_err(), "{bad}");
    }
}

#[test]
fn every_pinned_vector_is_core_deterministic() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("wire/vectors");
    for name in ["keyframe", "keyframe-no-engine", "diff"] {
        let text = std::fs::read_to_string(dir.join(format!("{name}.hex"))).unwrap();
        let bytes = unhex(&text);
        assert_eq!(whole(&bytes), Ok(()), "{name}");
        let envelope = cbor_core::Value::decode_owned(bytes).unwrap();
        let payload = envelope.get("payload").unwrap().as_bytes().unwrap();
        assert_eq!(whole(payload), Ok(()), "{name}'s payload");
    }
}
