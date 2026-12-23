#[cfg(feature = "declaration")]
pub mod declaration;
#[cfg(all(feature = "profile", any(unix, windows), not(target_arch = "wasm32")))]
pub mod profile;
#[cfg(all(
    feature = "projection-door",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod projection;
#[cfg(all(
    feature = "blob-door",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod blob_door;
#[cfg(all(
    feature = "blob-serve",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod blob_door_source;
#[cfg(all(
    feature = "domain-door",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod domain_door;
#[cfg(all(
    feature = "log-door",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod log_door;
#[cfg(feature = "projection-offer")]
pub mod projection_offer;
#[cfg(all(
    feature = "projection-provider",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod projection_provider;
#[cfg(all(
    feature = "projection-door",
    any(unix, windows),
    not(target_arch = "wasm32")
))]
pub mod resident_mere_proxy;
