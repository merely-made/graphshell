#![cfg(feature = "wrpc")]
extern crate wrpc_stable as wit_bindgen_wrpc;

mod oracle;
include!("oracle/suite.rs");

use wit_bindgen_wrpc::wrpc_transport::{Decode, Encode, ResourceOwn};
fn through_wrpc<T: Decode + Encode>(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut buf = BytesMut::from(bytes);
    let value = match T::Decoder::default().decode(&mut buf) {
        Ok(Some(v)) => v,
        Ok(None) => return Err("wRPC wanted more bytes".into()),
        Err(_) => return Err("wRPC refused the bytes".into()),
    };
    if !buf.is_empty() {
        return Err(format!("wRPC left {} bytes", buf.len()));
    }
    let mut out = BytesMut::new();
    let mut enc = T::Encoder::default();
    value
        .encode(&mut enc, &mut out)
        .map_err(|_| "wRPC could not encode".to_string())?;
    Ok(out.to_vec())
}
