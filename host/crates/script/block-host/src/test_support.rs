use std::path::PathBuf;

#[must_use]
pub fn fixture_guest_path() -> PathBuf {
    std::env::var_os("BLOCK_HOST_GUEST_WASM").map_or_else(
        || PathBuf::from(env!("BLOCK_HOST_FIXTURE_GUEST_WASM")),
        PathBuf::from,
    )
}

pub fn fixture_guest_wasm() -> Result<Vec<u8>, String> {
    let path = fixture_guest_path();
    std::fs::read(&path).map_err(|err| {
        format!(
            "block-host's fixture guest is missing at {} ({err}). Build it with \
             `rustup target add wasm32-wasip2` and a rebuild of block-host, or by hand: \
             cd <block-host>/guest && cargo build --target wasm32-wasip2 --release",
            path.display()
        )
    })
}
