use std::path::PathBuf;

fn path(var: &str, built: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| PathBuf::from(built), PathBuf::from)
}

#[must_use]
pub fn parser_guest_path() -> PathBuf {
    path("MOD_HOST_PARSER_WASM", env!("MOD_HOST_PARSER_FIXTURE_WASM"))
}

#[must_use]
pub fn viewer_guest_path() -> PathBuf {
    path("MOD_HOST_VIEWER_WASM", env!("MOD_HOST_VIEWER_FIXTURE_WASM"))
}

fn read(path: PathBuf, what: &str) -> Result<Vec<u8>, String> {
    std::fs::read(&path).map_err(|err| {
        format!(
            "mod-host's {what} fixture guest is missing at {} ({err}). Build it with \
             `rustup target add wasm32-wasip2` and a rebuild of mod-host, or by hand: \
             cd <mod-host>/guest-{what} && cargo build --target wasm32-wasip2 --release",
            path.display()
        )
    })
}

pub fn parser_guest_wasm() -> Result<Vec<u8>, String> {
    read(parser_guest_path(), "parser")
}

pub fn viewer_guest_wasm() -> Result<Vec<u8>, String> {
    read(viewer_guest_path(), "viewer")
}
