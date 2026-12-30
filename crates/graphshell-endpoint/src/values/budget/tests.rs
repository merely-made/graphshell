use crate::{
    Cross,
    values::{block_adapter, projections, scenes, scores, sheets, size, viewer},
};
use wit_bindgen_wrpc::{
    bytes::BytesMut,
    wrpc_core::{self, Decode, Encode},
};
mod generated {
    include!(concat!(env!("OUT_DIR"), "/data_rpc.rs"));
}
use generated::mere::script as rpc;
cross_scenes!(rpc::scenes);
cross_scores!(rpc::scores);
cross_sheets!(rpc::sheets);
cross_projections!(rpc::projections);
cross_block_adapter!(rpc::block_adapter);
cross_viewer!(rpc::viewer);

fn same<Local, Up>(native: Local)
where
    Local: serde::Serialize + Cross<Up> + Clone + PartialEq + std::fmt::Debug,
    Up: Encode + Decode + Cross<Local>,
{
    let mut buf = BytesMut::new();
    wrpc_core::pack(native.clone().cross(), &mut buf).unwrap();
    assert_eq!(
        size(&native),
        buf.len(),
        "{}",
        std::any::type_name::<Local>()
    );
    let round: Local = wrpc_core::unpack::<Up>(buf).unwrap().cross();
    assert_eq!(native, round);
}

#[test]
fn native_failure_bytes_and_trailing_input() {
    let value = projections::Failure::TooLarge(1048577);
    let mut bytes = BytesMut::new();
    let remote: rpc::projections::Failure = value.clone().cross();
    wrpc_core::pack(remote, &mut bytes).unwrap();
    assert_eq!(&bytes[..], [2, 0x81, 0x80, 0x40]);
    let native: projections::Failure =
        wrpc_core::unpack::<rpc::projections::Failure>(bytes.clone())
            .unwrap()
            .cross();
    assert_eq!(native, value);
    bytes.extend_from_slice(&[0]);
    assert!(wrpc_core::unpack::<rpc::projections::Failure>(bytes).is_err());
}

#[test]
fn integer_widths() {
    for x in [i64::MIN, i64::MAX, -1, 0, 1] {
        same::<_, i64>(x);
    }
    for bit in (7..64).step_by(7) {
        for n in [(1u64 << bit) - 1, 1u64 << bit] {
            same::<_, u64>(n);
        }
        let sign = 1i64 << (bit - 1);
        for n in [-sign - 1, -sign, sign - 1, sign] {
            same::<_, i64>(n);
        }
    }
    same::<_, u64>(u64::MAX);
    for n in [
        0, 1, 127, 128, 16383, 16384, 1048572, 1048573, 1048574, 1048576, 1048577,
    ] {
        same::<_, wit_bindgen_wrpc::bytes::Bytes>(vec![0u8; n]);
    }
}

#[test]
fn native_catalogue() {
    macro_rules! sample {
        ($m:ident::$t:ident, $json:literal) => {
            same::<$m::$t, rpc::$m::$t>(serde_json::from_str($json).unwrap());
        };
    }
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/catalogue.rs"
    ));
}

#[test]
fn viewer_boundary() {
    for delta in [0, 1, 2] {
        let mut v:viewer::ViewResult=serde_json::from_str(r#"{"scene":{"frame":{"spec":{"tag":"unbounded","val":{"x":0.5,"y":0.5}},"space":5},"sources":[],"spaces":[],"backdrops":[],"items":[],"relations":[],"relationConstraints":[],"arrangementOrder":[],"regions":[],"folds":[],"bounds":{"origin":{"x":0.5,"y":0.5},"size":{"w":0.5,"h":0.5}},"generation":5,"unmetHolds":[],"honoredHolds":[]},"sheet":{"width":0.5,"height":0.5,"ops":[]},"width":0.5,"height":0.5,"description":"π"}"#).unwrap();
        v.description.clear();
        let target = (1 << 20) - 1 + delta;
        v.description = "a".repeat(target - v.encoded_len() - 2);
        assert_eq!(v.encoded_len(), target);
        same::<viewer::ViewResult, rpc::viewer::ViewResult>(v);
    }
}

#[test]
fn block_adapter_boundary() {
    for delta in [0, 1, 2] {
        let mut v:block_adapter::ViewResult=serde_json::from_str(r#"{"scene":{"frame":{"spec":{"tag":"unbounded","val":{"x":0.5,"y":0.5}},"space":5},"sources":[],"spaces":[],"backdrops":[],"items":[],"relations":[],"relationConstraints":[],"arrangementOrder":[],"regions":[],"folds":[],"bounds":{"origin":{"x":0.5,"y":0.5},"size":{"w":0.5,"h":0.5}},"generation":5,"unmetHolds":[],"honoredHolds":[]},"sheet":{"width":0.5,"height":0.5,"ops":[]},"width":0.5,"height":0.5,"description":"π"}"#).unwrap();
        v.description.clear();
        let target = (1 << 20) - 1 + delta;
        v.description = "a".repeat(target - v.encoded_len() - 2);
        assert_eq!(v.encoded_len(), target);
        same::<block_adapter::ViewResult, rpc::block_adapter::ViewResult>(v);
    }
}
