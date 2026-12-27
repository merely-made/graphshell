use super::Graph;
use super::snapshot::unshared::Unshared;
use serde::Serialize;
use serde_json::ser::{CompactFormatter, Formatter};
use std::io;

struct UnsignedZero;

impl Formatter for UnsignedZero {
    fn write_f32<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        CompactFormatter.write_f32(writer, if value == 0.0 { 0.0 } else { value })
    }

    fn write_f64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        CompactFormatter.write_f64(writer, if value == 0.0 { 0.0 } else { value })
    }
}

pub fn state_bytes(value: &impl Serialize) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes,
        UnsignedZero,
    ))?;
    Ok(bytes)
}

pub fn replay_bytes(graph: &Graph) -> Result<Vec<u8>, serde_json::Error> {
    state_bytes(&(graph.to_snapshot_at(0), graph.facets()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decided {
    Entries(usize),
    Walk,
    Whole,
}

pub fn replay_equal(a: &Graph, b: &Graph) -> Result<(bool, Decided), serde_json::Error> {
    match a.unshared_state(b) {
        Unshared::Entries(pairs) => {
            for (x, y) in &pairs {
                if state_bytes(x)? != state_bytes(y)? {
                    return Ok((false, Decided::Walk));
                }
            }
            Ok((true, Decided::Entries(pairs.len())))
        },
        Unshared::Differ(_) => Ok((false, Decided::Walk)),
        Unshared::Whole(_) => Ok((replay_bytes(a)? == replay_bytes(b)?, Decided::Whole)),
    }
}
