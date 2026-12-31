//! Distinguish frame delivery, the initial byte reservation and a hard limit.
use super::CHUNK;
use wit_bindgen_wrpc::{
    bytes::BytesMut,
    tokio_util::codec::{Decoder, Encoder},
    wasm_tokio::{CoreVecDecoderBytes, DEFAULT_MAX_INITIAL_CAPACITY, Leb128Encoder},
    wrpc_core::StreamDecoderBytes,
};

#[test]
fn the_initial_reservation_is_not_a_limit() {
    // A ready stream with just its announced length. No payload.
    let mut src = BytesMut::from(&[1_u8][..]);
    let announced = 2 * DEFAULT_MAX_INITIAL_CAPACITY;
    Leb128Encoder
        .encode(u32::try_from(announced).unwrap(), &mut src)
        .unwrap();
    let mut bounded = BytesMut::from(&src[1..]);
    let mut generated: StreamDecoderBytes = StreamDecoderBytes::default();
    let before = src.capacity();
    assert!(generated.decode(&mut src).unwrap().is_none());
    println!(
        "RC.3 stream decoder, prefix only: {before} -> {} bytes capacity",
        src.capacity()
    );
    assert!(src.capacity() >= DEFAULT_MAX_INITIAL_CAPACITY);

    // wasm-tokio has a real maximum, but the generated stream uses Default.
    let mut lower = CoreVecDecoderBytes::<0>::with_max_len(u32::try_from(CHUNK).unwrap());
    let before = bounded.capacity();
    assert!(lower.decode(&mut bounded).is_err());
    assert!(bounded.capacity() <= before);
}

/// Exercise the generated call too. Deliberately leave out the payload
/// and path close; a mere end-of-input error would not prove early refusal.
#[tokio::test]
async fn a_fragmented_announcement_fails_before_eof_on_both_generated_paths() {
    use super::fixture::{api, bounded};
    use wit_bindgen_wrpc::wrpc_core::{FrameEncoder, FrameRef, InvokeError, ReceiveError};

    for member in [0, 1] {
        let mut wire = BytesMut::new();
        let mut send = |path: &[usize], data: &[u8]| {
            FrameEncoder
                .encode(FrameRef { path, data }, &mut wire)
                .unwrap();
        };
        send(&[], &[0, 0]);
        send(&[], &[]);
        if member == 1 {
            send(&[0, member], &[1]); // pending completion resolves to a refusal
        }
        let mut prefix = BytesMut::new();
        Leb128Encoder.encode(u32::MAX, &mut prefix).unwrap();
        for octet in &prefix {
            send(&[0, member], std::slice::from_ref(octet));
        }
        let (pending, io) = api::read(bounded(tokio::io::sink(), &wire[..], CHUNK))
            .await
            .unwrap();
        let error = io.await.unwrap_err();
        let InvokeError::Response(ReceiveError::Decode(ref reason)) = error else {
            panic!("wrong rejection: {error:?}")
        };
        assert_eq!(reason.to_string(), "transfer length exceeds budget");
        drop(pending);
    }
}
