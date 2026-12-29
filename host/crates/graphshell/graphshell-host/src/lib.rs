#[cfg(feature = "mere-host")]
pub(crate) type GraphAdmissionValidator = pandect::GraphAdmissionValidator<kernel::graph::Graph>;
#[cfg(any(feature = "coop", feature = "mere-host", feature = "pinned-shacl"))]
pub(crate) type GraphSession<B> = pandect::GraphSession<B, kernel::graph::Graph>;
#[cfg(feature = "mere-host")]
pub(crate) type GraphValidator = pandect::GraphValidator<kernel::graph::Graph>;
#[cfg(any(feature = "mere-host", all(test, any(feature = "coop", feature = "pinned-shacl"))))]
pub(crate) type MereSessions<B> = pandect::MereSessions<B, kernel::graph::Graph>;
#[cfg(feature = "mere-host")]
pub(crate) type Pending = pandect::Pending<kernel::graph::Graph>;
#[cfg(feature = "mere-host")]
pub(crate) type PendingMerge = pandect::PendingMerge<kernel::graph::Graph>;
#[cfg(any(feature = "mere-host", feature = "pinned-shacl"))]
pub(crate) type PinnedView = pandect::PinnedView<kernel::graph::Graph>;
#[cfg(feature = "mere-host")]
pub(crate) type Reverted = pandect::Reverted<kernel::graph::Graph>;

pub mod accessibility;
#[cfg(feature = "link-inspection")]
pub mod access_inspection;
#[cfg(feature = "admission")]
pub mod admission;
pub mod canary;
#[cfg(all(feature = "coop", not(target_arch = "wasm32")))]
pub mod coop;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod carrier;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod endpoint_catalog;
#[cfg(feature = "link-inspection")]
pub mod connection_answer;
#[cfg(feature = "link-inspection")]
pub mod field_inspection;
#[cfg(feature = "clip")]
pub mod clip;
#[cfg(feature = "mere-host")]
pub mod coupling_edit;
#[cfg(feature = "mere-host")]
pub mod document_checkpoint;
#[cfg(feature = "mere-host")]
pub mod handlers;
#[cfg(feature = "goal-surface")]
pub mod goal_surface;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod invitation;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod lifecycle;
#[cfg(feature = "link-inspection")]
pub mod link_inspection;
#[cfg(feature = "product")]
pub mod local_locations;
#[cfg(feature = "projection")]
pub mod local_projection;
#[cfg(feature = "link-inspection")]
pub mod node_presentation;
#[cfg(feature = "link-inspection")]
pub mod presentation_binding;
#[cfg(feature = "product")]
pub mod product;
#[cfg(feature = "projection")]
pub mod projection_compare;
#[cfg(feature = "projection")]
pub mod projection_compile;
#[cfg(all(feature = "projection-dynamics", feature = "physics-engine"))]
pub mod projection_dynamics_compare;
#[cfg(feature = "projection")]
pub mod projection_save;
#[cfg(feature = "link-inspection")]
pub mod promoted_links;
#[cfg(feature = "page-markup")]
pub mod page_markup;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod wire;
#[cfg(feature = "board")]
pub mod board;
pub mod live_endpoint;
#[cfg(feature = "live-view")]
pub mod live_view;
#[cfg(feature = "mere-host")]
pub mod mere_host;
#[cfg(feature = "mere-host")]
mod mere_host_fixture;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod network_carrier;
#[cfg(all(feature = "pinned-shacl", not(target_arch = "wasm32")))]
pub mod pinned_shacl;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod policy_projection;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod projection_host;
#[cfg(all(feature = "webrtc-session", not(target_arch = "wasm32")))]
pub mod signaling;
#[cfg(all(feature = "mere-query", not(target_arch = "wasm32")))]
pub mod query_host;
#[cfg(feature = "service-query")]
pub mod service_query;
#[cfg(feature = "mere-host")]
pub mod resident_host;
pub mod resume;
#[cfg(feature = "mere-host")]
pub mod session_item;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod session_loop;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod session_notices;
pub mod sessions;
pub mod view;
#[cfg(feature = "webrtc-join")]
pub mod webrtc_door;
#[cfg(feature = "webrtc-join")]
pub mod webrtc_join;
#[cfg(all(feature = "webrtc-session", not(target_arch = "wasm32")))]
pub mod webrtc_session;
