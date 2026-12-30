//! Count lengths, not bytes. For these WIT records, tuples, variants, lists,
//! options and scalars, Postcard's varints have the same *widths* as wRPC
//! (including zigzag vs signed LEB). Only wRPC encodes transmitted values.
use postcard::{Error, Result, ser_flavors::Flavor};

struct Count(usize);

impl Count {
    fn add(&mut self, n: usize) -> Result<()> {
        self.0 = self.0.checked_add(n).ok_or(Error::SerializeBufferFull)?;
        Ok(())
    }
}

impl Flavor for Count {
    type Output = usize;
    fn try_extend(&mut self, bytes: &[u8]) -> Result<()> {
        self.add(bytes.len())
    }
    fn try_push(&mut self, _: u8) -> Result<()> {
        self.add(1)
    }
    fn finalize(self) -> Result<usize> {
        Ok(self.0)
    }
}

/// Byte budget for the supported native WIT value catalogue only. Reject
/// serialization failure or counter overflow as above any admissible limit.
pub(crate) fn size<T: serde::Serialize>(value: &T) -> usize {
    postcard::serialize_with_flavor(value, Count(0)).unwrap_or(usize::MAX)
}

#[test]
fn counter_overflow_is_an_error() {
    assert!(Count(usize::MAX).try_push(0).is_err());
    assert!(Count(usize::MAX - 1).try_extend(&[0, 1]).is_err());
}

impl super::viewer::ViewResult {
    /// Size of this view as a wRPC value, excluding transport framing.
    pub fn encoded_len(&self) -> usize {
        size(self)
    }
}

impl super::block_adapter::ViewResult {
    /// Size of this view as a wRPC value, excluding transport framing.
    pub fn encoded_len(&self) -> usize {
        size(self)
    }
}

#[cfg(all(test, feature = "wrpc"))]
mod tests;
