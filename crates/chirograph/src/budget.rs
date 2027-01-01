//! Shared admission accounting for staging and opening sealed projections.
//! These are application charges, not a proxy for process RSS.
use crate::envelope::EnvelopeError;
use serde::{
    Deserialize, Deserializer,
    de::{Error, SeqAccess, Visitor},
};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub bytes: usize,
    pub rows: usize,
    pub work: usize,
    /// Remaining headroom that may be reserved before consuming elements.
    pub eager: usize,
}

fn exhausted() -> EnvelopeError {
    EnvelopeError::Payload("projection budget exceeded".into())
}

#[derive(Clone, Debug)]
pub struct Budget {
    used: Arc<AtomicUsize>,
    limit: usize,
}
#[derive(Debug)]
pub struct Lease {
    budget: Budget,
    bytes: usize,
}

impl Budget {
    pub fn new(limit: usize) -> Self {
        Self {
            used: Arc::default(),
            limit,
        }
    }
    pub fn available(&self) -> usize {
        self.limit - self.used.load(Ordering::Acquire)
    }
    /// Charge a source, private destination, concurrent decode or retained
    /// state. Keep the lease as long as the corresponding storage is live.
    /// # Errors
    /// The host cannot admit this reservation alongside existing work.
    pub fn reserve(&self, bytes: usize) -> Result<Lease, EnvelopeError> {
        self.used
            .try_update(Ordering::AcqRel, Ordering::Acquire, |old| {
                old.checked_add(bytes).filter(|&n| n <= self.limit)
            })
            .map_err(|_| exhausted())?;
        Ok(Lease {
            budget: self.clone(),
            bytes,
        })
    }
}
/// Keep the application charge attached to the value through validation
/// and publication. Dropping a rejected value releases it too.
#[derive(Debug)]
pub struct Reserved<T> {
    value: T,
    lease: Lease,
}
impl<T> std::ops::Deref for Reserved<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}
impl<T> Reserved<T> {
    pub fn charged(&self) -> usize {
        self.lease.bytes
    }
}

impl Budget {
    /// The caller separately holds the source or staging reservation.
    /// Allow input-sized nested data plus the checked table, reference and
    /// fanout charges. Reserve before decoding and return unused headroom.
    /// # Errors
    /// Refuses invalid envelopes and any reservation over the shared limit.
    pub fn open<P: crate::envelope::Enveloped>(
        &self,
        input: &[u8],
        limits: Limits,
    ) -> Result<Reserved<P>, EnvelopeError> {
        self.open_with_headroom(input, limits, None)
    }

    /// A host can prepare its allocator on the first nonempty, checked
    /// table. The callback receives the authenticated payload length,
    /// table storage in bytes, and the unspent eager allowance. Any
    /// temporary storage must fit that allowance and be freed on return.
    /// # Errors
    /// As for [`Self::open`]. A declined hint is not a decode failure.
    pub fn open_with_headroom<P: crate::envelope::Enveloped>(
        &self,
        input: &[u8],
        mut limits: Limits,
        prepare: Option<fn(usize, usize, usize)>,
    ) -> Result<Reserved<P>, EnvelopeError> {
        limits.bytes = limits.bytes.min(self.available());
        let mut lease = self.reserve(limits.bytes)?;
        let sealed = crate::envelope::Envelope::read(input)?;
        let mut meter = Meter::new(sealed.payload_bytes().len(), limits)?;
        meter.prepare = prepare;
        let value = sealed.payload_metered(&mut meter)?;
        let unused = meter.remaining.bytes;
        self.used.fetch_sub(unused, Ordering::Release);
        lease.bytes -= unused;
        Ok(Reserved { value, lease })
    }
}

impl Lease {
    pub fn hold<T>(self, value: T) -> Reserved<T> {
        Reserved { value, lease: self }
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Ordering::Release);
    }
}

#[doc(hidden)]
pub struct Meter {
    remaining: Limits,
    prepare: Option<fn(usize, usize, usize)>,
}
impl Meter {
    pub(crate) fn new(bytes: usize, limits: Limits) -> Result<Self, EnvelopeError> {
        let mut m = Self {
            remaining: limits,
            prepare: None,
        };
        m.charge(bytes)?;
        Ok(m)
    }
    pub(crate) fn charge(&mut self, n: usize) -> Result<(), EnvelopeError> {
        self.remaining.bytes = self.remaining.bytes.checked_sub(n).ok_or_else(exhausted)?;
        Ok(())
    }
    pub(crate) fn rows(&mut self, n: usize) -> Result<(), EnvelopeError> {
        self.remaining.rows = self.remaining.rows.checked_sub(n).ok_or_else(exhausted)?;
        self.charge(
            n.checked_mul(std::mem::size_of::<crate::SharedOffer>())
                .ok_or_else(exhausted)?,
        )
    }
    pub(crate) fn work(&mut self, n: usize) -> Result<(), EnvelopeError> {
        self.remaining.work = self.remaining.work.checked_sub(n).ok_or_else(exhausted)?;
        Ok(())
    }
    pub(crate) fn decode<T>(
        &mut self,
        size: usize,
        f: impl FnOnce() -> Result<T, EnvelopeError>,
    ) -> Result<T, EnvelopeError> {
        let _scope = Restore(
            CURRENT.replace(Some((size, self.remaining))),
            PREPARE.replace(self.prepare.take()),
        );
        let out = f()?;
        if let Some((_, remaining)) = CURRENT.get() {
            self.remaining = remaining
        }
        Ok(out)
    }
}

// Serde's field hooks have no context argument. Install the caller's limits
// only for this synchronous decode, restoring any enclosing scope on unwind.
thread_local! {static CURRENT:Cell<Option<(usize,Limits)>>=const{Cell::new(None)};}
type Prepare = fn(usize, usize, usize);
thread_local! {static PREPARE:Cell<Option<Prepare>>=const{Cell::new(None)};}
struct Restore(Option<(usize, Limits)>, Option<Prepare>);
impl Drop for Restore {
    fn drop(&mut self) {
        PREPARE.set(self.1);
        CURRENT.set(self.0)
    }
}

pub(crate) fn table<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct Read<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Read<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("definite bounded table")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let n = seq
                .size_hint()
                .ok_or_else(|| A::Error::custom("missing table length"))?;
            let bytes = n
                .checked_mul(size_of::<T>())
                .ok_or_else(|| A::Error::custom("table size overflow"))?;
            let mut out = Vec::new();
            let (input, mut limits) = CURRENT
                .get()
                .ok_or_else(|| A::Error::custom("missing budget"))?;
            if n > input || n > limits.rows || bytes > limits.bytes {
                return Err(A::Error::custom("table exceeds budget"));
            }
            let eager = bytes <= limits.eager;
            if eager
                && bytes != 0
                && let Some(prepare) = PREPARE.take()
            {
                prepare(input, bytes, limits.eager.min(limits.bytes));
            }
            limits.bytes -= bytes;
            if eager {
                limits.eager -= bytes;
                out.try_reserve_exact(n).map_err(A::Error::custom)?;
            }
            CURRENT.set(Some((input, limits)));
            while let Some(row) = seq.next_element()? {
                if out.len() == n {
                    return Err(A::Error::custom("extra table row"));
                }
                if out.len() == out.capacity() {
                    out.try_reserve_exact((n - out.len()).min(out.len().max(1)))
                        .map_err(A::Error::custom)?;
                }
                out.push(row)
            }
            if out.len() != n {
                return Err(A::Error::custom("incomplete table"));
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Read(std::marker::PhantomData))
}

impl Limits {
    /// Input-relative ceiling for the convenience reader. Hosts with
    /// outstanding work should pass their remaining allowance instead.
    pub fn for_input(n: usize) -> Self {
        Self {
            bytes: n.saturating_mul(32),
            rows: n,
            work: n.saturating_mul(4),
            eager: n,
        }
    }
}
