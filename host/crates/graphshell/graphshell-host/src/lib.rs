// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The serving half of a Graphshell session.
//!
//! What a host needs to serve projections to an admitted peer, without the
//! `graphshell` port: Graphshell's admission (the action triple and its
//! check), the accept path over any [`transport`] stream, the CBOR Sequence
//! codec, the admitted session loop with its authority re-read and its
//! pushed notices, the resident endpoint catalog that names routes, the
//! projection host that runs accept loops over a catalog, and the WebRTC
//! door's sans-I/O core and join (Graphshell stack lift plan, L2, ruling R4;
//! transport agnosticism note, rulings T1, T2 and T6).
//!
//! The seam below this crate is an admitted byte stream plus the ingress
//! facts admission read (T1). Every carrier reaches it: a QUIC stream through
//! [`carrier::accept_projection_session`], a stream some other path accepted
//! through [`carrier::admit_accepted_session`], an in-process door's duplex
//! through [`carrier::admit_stream`], and a message channel that hands over
//! the hello as bytes through [`admission::admit_session`]. All four end in
//! the one action check, [`admission::serves_action`]. Inside every stream
//! [`wire`] reads and writes canonical CBOR Sequence items (engine split D210).
//!
//! The application side is elsewhere: the door an application dials is
//! `graphshell_door`, and the client state and session drivers are
//! `graphshell_client`. The brokers a resident runs over this crate (the app
//! door's server, the browser host) are Djinn's `door` module.
//!
//! ## Features
//!
//! | Feature | Modules |
//! |---|---|
//! | none | [`resume`], [`live_endpoint`] and [`canary`] (fixture endpoints), [`view`] (the projection receipt views) and [`sessions`] (the session switcher's receipt; its endpoint spawning needs `native`) |
//! | `admission` | [`admission`] |
//! | `webrtc-join` (default) | [`webrtc_door`], [`webrtc_join`] |
//! | `native` | [`carrier`], [`invitation`], [`wire`], [`lifecycle`], [`session_loop`], [`session_notices`], [`endpoint_catalog`], [`projection_host`], [`network_carrier`], [`policy_projection`], and the host halves of [`webrtc_door`] |
//! | `coop` | [`coop`] (the owner, the guest, `control` and `network`; on top of `native` and `custody-client`) |
//! | `webrtc-session` | `webrtc_session` and [`projection_host`]'s WebRTC door |
//! | `mere-host` | [`mere_host`], [`coupling_edit`], [`handlers`], [`session_item`], [`resident_host`] (the mere endpoint closure, engine split D68) |
//! | `pinned-shacl` | [`pinned_shacl`] (native kept-source validation and evidence revision check) |
//! | `clip` | [`clip`] (graph insertion for a Fleece clip, engine split D100) |
//! | `link-inspection` | [`access_inspection`], [`field_inspection`], [`link_inspection`], [`presentation_binding`], [`node_presentation`], [`promoted_links`] (read-only inspection over the kernel graph; synthesis plan P0) |
//! | `projection` | [`projection_compile`], [`projection_compare`], [`projection_save`], [`local_projection`] (projection compile, comparison and save over a dataset) |
//! | `projection-dynamics` | `projection_dynamics_compare` (with `physics-engine`; dynamics previews over the canvas) |
//! | `product` | [`product`], [`local_locations`] (the pure half of the product operations, on top of `mere-host`) |
//! | `test-support` | `mere_host::placement_test_graph`, for products' tests (a dev-dependency feature only) |
//!
//! The default build, `admission` and no features at all build for
//! `wasm32-unknown-unknown` (a browser build also needs
//! `--cfg getrandom_backend="wasm_js"`). `native` is for native targets: its
//! modules are compiled out on wasm32, but its dependencies are not meant to
//! build there.


// pandect's graph-generic types over this crate's graph, one alias each (engine split D244).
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
/// One holder-owned graph with an invited guest (engine split D88).
#[cfg(all(feature = "coop", not(target_arch = "wasm32")))]
pub mod coop;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod carrier;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod endpoint_catalog;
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
/// An owner's invitation of one guest into one session (case 1060).
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod invitation;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod lifecycle;
#[cfg(feature = "link-inspection")]
pub mod link_inspection;
/// The one rule that withholds local file locations from an export.
#[cfg(feature = "product")]
pub mod local_locations;
/// Executable projection editing without a browser or widget owner.
#[cfg(feature = "projection")]
pub mod local_projection;
#[cfg(feature = "link-inspection")]
pub mod node_presentation;
#[cfg(feature = "link-inspection")]
pub mod presentation_binding;
/// The pure half of the reference app's product operations (synthesis plan P0).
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
/// Promoted link Resources: the read-only half.
#[cfg(feature = "link-inspection")]
pub mod promoted_links;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod wire;
/// A mounted remote scene as Pictograph's board (stack lift plan, P10).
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
/// The WebRTC door's HTTP signaling listener, lifted from Turnstone's C4
/// host (mere-cli Q3, D5).
#[cfg(all(feature = "webrtc-session", not(target_arch = "wasm32")))]
pub mod signaling;
/// One granted SPARQL query served to an invited guest (mere-cli Q2).
#[cfg(all(feature = "mere-query", not(target_arch = "wasm32")))]
pub mod query_host;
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
