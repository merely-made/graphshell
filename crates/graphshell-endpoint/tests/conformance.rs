#![cfg(feature = "wrpc")]

mod oracle;
include!("oracle/suite.rs");

use wit_bindgen_wrpc::wrpc_core::{Decode, Encode, ResourceOwn};
fn through_wrpc<T: Decode + Encode>(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let v: T = wit_bindgen_wrpc::wrpc_core::unpack(bytes).map_err(|e| e.to_string())?;
    let mut dst = BytesMut::new();
    wit_bindgen_wrpc::wrpc_core::pack(v, &mut dst).map_err(|e| e.to_string())?;
    Ok(dst.to_vec())
}

#[test]
fn upstream_requires_complete_value_and_respects_our_size_unit() {
    use wit_bindgen_wrpc::bytes::Bytes;
    use wit_bindgen_wrpc::wrpc_core::{UnpackError, pack, unpack};
    assert!(matches!(
        unpack::<u32>(&[3u8, 0][..]),
        Err(UnpackError::TrailingBytes)
    ));
    assert!(matches!(
        unpack::<u32>(&[0x80u8][..]),
        Err(UnpackError::Incomplete)
    ));
    assert!(unpack::<w::Bag>(&[0u8, 0, 0xff, 0xff, 0xff, 0xff, 0x0f][..]).is_err());
    for n in [
        0usize, 123, 127, 128, 16383, 16384, 1048572, 1048573, 1048574, 1048576, 1048577,
    ] {
        let src = vec![0; n];
        let local = oracle::size(&src);
        let mut dst = BytesMut::new();
        pack(Bytes::from(src), &mut dst).unwrap();
        assert_eq!(dst.len(), local);
    }
}
