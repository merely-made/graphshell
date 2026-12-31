//! Ingress policy for *only* keyframes.read. The large binding requires
//! pending body + pending completion. Small inline values use the normal
//! projection binding. Frame decoding and value decoding remain upstream.
use super::CHUNK;
use std::{
    io,
    task::{Context, Poll, ready},
};
use tokio::io::{AsyncRead, AsyncWrite};
use wit_bindgen_wrpc::{
    bytes::BytesMut,
    tokio_util::codec::{Decoder, Encoder},
    wasm_tokio::{Leb128DecoderU32, cm::ResultDecoder},
    wrpc_core::{
        Codec, FrameDecoder, Framed, Invoke, InvokeError, Receive, ReceiveError, Transmit,
        UnitCodec,
    },
};

fn invalid(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

// Only the leading lengths matter here. Delegate both the LEB and the
// result tag to upstream. Keep at most one tag and a u32 prefix across
// fragments, never a second copy of the body. The generated decoder owns
// the data, including UTF-8, the meaning of the result and stream closure.
#[derive(Clone, Copy)]
struct Budget {
    prefix: [u8; 6],
    used: usize,
    remaining: usize,
    left: usize,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Body,
    Result,
    End,
}

impl Budget {
    fn new(left: usize, kind: Kind) -> Self {
        Self {
            prefix: [0; 6],
            used: 0,
            remaining: 0,
            left,
            kind,
        }
    }

    fn check(&mut self, data: &[u8]) -> io::Result<()> {
        if data.is_empty() {
            if self.used != 0 || self.remaining != 0 || matches!(self.kind, Kind::Result) {
                return Err(invalid("truncated transfer"));
            }
            self.kind = Kind::End;
            return Ok(());
        }
        let mut payload = data.len();
        if self.remaining == 0 {
            let old = self.used;
            let take = data.len().min(self.prefix.len() - old);
            self.used += take;
            self.prefix[old..self.used].copy_from_slice(&data[..take]);
            let mut head = BytesMut::from(&self.prefix[..self.used]);
            let length = match self.kind {
                Kind::Body => Leb128DecoderU32.decode(&mut head)?,
                Kind::Result => ResultDecoder::new(UnitCodec, Leb128DecoderU32)
                    .decode(&mut head)?
                    .map(|value| value.err().unwrap_or(0)),
                Kind::End => return Err(invalid("trailing data")),
            };
            let Some(n) = length.map(|n| n as usize) else {
                if self.used == self.prefix.len() {
                    return Err(invalid("invalid length"));
                }
                return Ok(());
            };
            if n > CHUNK || n > self.left || (n == 0 && matches!(self.kind, Kind::Body)) {
                return Err(invalid("transfer length exceeds budget"));
            }
            payload -= take - head.len();
            self.used = 0;
            self.left -= n;
            self.remaining = n;
            if matches!(self.kind, Kind::Result) {
                self.kind = Kind::End
            }
        }
        // This profile permits one byte vector per paced frame. Coalescing
        // can otherwise grow the value returned by StreamDecoderBytes.
        self.remaining = self
            .remaining
            .checked_sub(payload)
            .ok_or_else(|| invalid("multiple values in a fragment"))?;
        Ok(())
    }
}

pub(crate) struct Guard<D> {
    inner: D,
    body: Budget,
    completion: Budget,
}

impl<D> Guard<D> {
    fn new(inner: D, total: usize) -> Self {
        Self {
            inner,
            body: Budget::new(total, Kind::Body),
            completion: Budget::new(CHUNK, Kind::Result),
        }
    }
}

impl<D: Decoder<Error = io::Error>> Decoder for Guard<D> {
    type Item = D::Item;
    type Error = io::Error;
    fn decode(&mut self, data: &mut BytesMut) -> io::Result<Option<D::Item>> {
        if ![0, 0].starts_with(data) {
            return Err(invalid("expected pending body and completion"));
        }
        if data.len() < 2 {
            return Ok(None);
        }
        self.inner.decode(data)
    }
}

impl<D: Receive> Receive for Guard<D> {
    fn poll_receive(
        &mut self,
        cx: &mut Context<'_>,
        path: &[usize],
        src: &mut BytesMut,
    ) -> Poll<Result<(), ReceiveError>> {
        let budget = match path {
            // Single function result, then member of the result tuple.
            [0, 0] => &mut self.body,
            [0, 1] => &mut self.completion,
            _ => return Poll::Ready(Err(ReceiveError::UnknownPath)),
        };
        // Receive may park without taking any input. Commit only what it took.
        let mut next = *budget;
        next.check(src)?;
        ready!(self.inner.poll_receive(cx, path, src))?;
        *budget = next;
        Poll::Ready(Ok(()))
    }
    fn is_complete(&self) -> bool {
        self.inner.is_complete()
    }
}

pub(crate) struct Bounded<C>(C, usize);
pub(crate) fn bounded<I, O>(tx: O, rx: I, total: usize) -> Bounded<Framed<I, O>>
where
    I: AsyncRead,
    O: AsyncWrite,
{
    let mut carrier = Framed::new(tx, rx);
    *carrier.rx.decoder_mut() = FrameDecoder::new(2);
    Bounded(carrier, total)
}

impl<C: Invoke> Invoke for Bounded<C> {
    type Invocation<E, D>
        = C::Invocation<E, Guard<D>>
    where
        E: Transmit + Send + 'static,
        D: Receive + Send + 'static;

    fn invoke_with<E, D, T>(
        self,
        codec: Codec<E, D>,
        instance: &str,
        func: &str,
        params: T,
    ) -> impl Future<Output = Result<(D::Item, Self::Invocation<E, D>), InvokeError>>
    + Send
    + use<C, E, D, T>
    where
        E: Transmit + Encoder<T, Error = io::Error> + Send + 'static,
        D: Decoder<Error = io::Error> + Receive + Send + 'static,
        D::Item: Send,
    {
        let guarded = Codec {
            enc: codec.enc,
            dec: Guard::new(codec.dec, self.1),
        };
        self.0.invoke_with(guarded, instance, func, params)
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use std::task::Waker;
    use wit_bindgen_wrpc::{wasm_tokio::Leb128Encoder, wrpc_core::StreamDecoderBytes};

    #[derive(Default)]
    struct Spy {
        calls: usize,
        park: bool,
    }
    impl Receive for Spy {
        fn poll_receive(
            &mut self,
            _: &mut Context<'_>,
            _: &[usize],
            src: &mut BytesMut,
        ) -> Poll<Result<(), ReceiveError>> {
            self.calls += 1;
            if std::mem::take(&mut self.park) {
                return Poll::Pending;
            }
            src.clear();
            Poll::Ready(Ok(()))
        }
        fn is_complete(&self) -> bool {
            false
        }
    }

    fn length(n: u32) -> BytesMut {
        let mut bytes = BytesMut::new();
        Leb128Encoder.encode(n, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn fragmented_prefix_and_completion_preserve_payload_boundaries() {
        let mut cx = Context::from_waker(Waker::noop());
        let mut guarded = Guard::new(Spy::default(), CHUNK);
        let mut body = length(CHUNK as u32);
        body.resize(body.len() + CHUNK, 0xab);
        let mut refusal = BytesMut::from(&[1_u8][..]);
        refusal.extend_from_slice(&length(130));
        refusal.resize(refusal.len() + 130, b'x');
        for (member, mut data) in [(0, body), (1, refusal)] {
            while !data.is_empty() {
                let mut fragment = data.split_to(1);
                assert!(matches!(
                    guarded.poll_receive(&mut cx, &[0, member], &mut fragment),
                    Poll::Ready(Ok(()))
                ));
            }
            assert!(matches!(
                guarded.poll_receive(&mut cx, &[0, member], &mut BytesMut::new()),
                Poll::Ready(Ok(()))
            ));
            assert!(matches!(
                guarded.poll_receive(&mut cx, &[0, member], &mut length(1)),
                Poll::Ready(Err(_))
            ));
        }
        assert_eq!(guarded.body.left, 0);
        assert_eq!(guarded.completion.left, CHUNK - 130);
        for path in [&[0][..], &[0, 2], &[0, 0, 0]] {
            assert!(matches!(
                guarded.poll_receive(&mut cx, path, &mut length(1)),
                Poll::Ready(Err(ReceiveError::UnknownPath))
            ));
        }
        for bad in [&[0, 1][..], &[0, 0, 0], &[1]] {
            let mut guard: Guard<StreamDecoderBytes> =
                Guard::new(StreamDecoderBytes::default(), CHUNK);
            assert!(guard.decode(&mut BytesMut::from(bad)).is_err());
        }
    }

    #[test]
    fn reject_announcements_before_reserve() {
        let mut ready = BytesMut::from(&[1_u8][..]);
        ready.extend_from_slice(&length(u32::MAX));
        let capacity = ready.capacity();
        let decoder: StreamDecoderBytes = StreamDecoderBytes::default();
        assert!(Guard::new(decoder, CHUNK).decode(&mut ready).is_err());
        assert_eq!(ready.capacity(), capacity);

        let mut cx = Context::from_waker(Waker::noop());
        for path in [0, 1] {
            for n in [CHUNK as u32 + 1, u32::MAX] {
                let mut bytes = length(n);
                if path == 1 {
                    let mut refusal = BytesMut::from(&[1_u8][..]);
                    refusal.extend_from_slice(&bytes);
                    bytes = refusal;
                }
                for cut in 0..bytes.len() {
                    let mut dec = Guard::new(Spy::default(), CHUNK * 2);
                    let mut last = bytes.clone();
                    if cut > 0 {
                        assert!(matches!(
                            dec.poll_receive(&mut cx, &[0, path], &mut last.split_to(cut)),
                            Poll::Ready(Ok(()))
                        ));
                    }
                    let before = dec.inner.calls;
                    assert!(matches!(
                        dec.poll_receive(&mut cx, &[0, path], &mut last),
                        Poll::Ready(Err(_))
                    ));
                    assert_eq!(dec.inner.calls, before, "finishing octet reached codec");
                }
            }
        }
    }

    #[test]
    fn only_consumed_chunks_count_and_atomic_units_cannot_coalesce() {
        let mut cx = Context::from_waker(Waker::noop());
        let mut check = Guard::new(
            Spy {
                park: true,
                calls: 0,
            },
            CHUNK,
        );
        let mut bytes = length(CHUNK as u32);
        bytes.resize(bytes.len() + CHUNK, 0);
        assert!(
            check
                .poll_receive(&mut cx, &[0, 0], &mut bytes)
                .is_pending()
        );
        assert_eq!(check.body.left, CHUNK);
        assert!(matches!(
            check.poll_receive(&mut cx, &[0, 0], &mut bytes),
            Poll::Ready(Ok(()))
        ));
        assert_eq!(check.body.left, 0);
        assert!(matches!(
            check.poll_receive(&mut cx, &[0, 0], &mut length(1)),
            Poll::Ready(Err(_))
        ));
        for bad in [&[1, 0, 1, 0][..], &[0], &[255; 5]] {
            assert!(Budget::new(CHUNK, Kind::Body).check(bad).is_err());
        }
        for partial in [&[128][..], &[2, 1]] {
            let mut budget = Budget::new(CHUNK, Kind::Body);
            budget.check(partial).unwrap();
            assert!(budget.check(&[]).is_err());
        }
    }
}
