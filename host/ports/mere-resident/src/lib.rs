#![doc(html_no_source)]

pub(crate) type DroppedChoice = pandect::DroppedChoice<kernel::graph::Graph>;
pub(crate) type GraphAdmissionValidator = pandect::GraphAdmissionValidator<kernel::graph::Graph>;
pub(crate) type GraphCandidate = pandect::graph_codicil::GraphCandidate<kernel::graph::Graph>;
pub(crate) type GraphValidator = pandect::GraphValidator<kernel::graph::Graph>;
pub(crate) type MereSessions<B> = pandect::MereSessions<B, kernel::graph::Graph>;
pub(crate) type PendingMerge = pandect::PendingMerge<kernel::graph::Graph>;
#[cfg(test)]
pub(crate) type ProductCodicilV3 = pandect::product_codicil::ProductCodicilV3<kernel::graph::Graph>;
#[cfg(test)]
pub(crate) type ProfiledProductCodicil =
    pandect::product_codicil::ProfiledProductCodicil<kernel::graph::Graph>;
#[cfg(test)]
pub(crate) type SyncProjection = pandect::personal_sync::SyncProjection<kernel::graph::Graph>;

pub mod applications;
pub mod authority_guest;
pub mod build_identity;
pub mod conditions;
pub mod control_lock;
pub mod custody;
pub mod domain_client;
pub mod domain_registry;
pub mod door;
pub mod embedded_reservoir;
pub mod identity_ui;
pub mod lock_triggers;
mod mesh_author_release;
pub mod pairing;
pub mod personal_sync;
pub mod personal_facts;
pub mod projects;
pub mod resident;
pub mod resident_blob_door;
pub mod resident_blobs;
pub mod resident_devices;
pub mod listed_mesh;
pub mod resident_distillery;
pub mod resident_events;
pub mod resident_holder;
pub mod resident_pages;
pub mod resident_releases;
pub mod resident_inference;
pub mod resident_mere;
mod resident_mere_coop_identity;
pub mod remote_search;
pub mod friend_reading;
pub mod resident_projection;
pub mod resident_reservoir;
pub mod retained_custody;
pub mod reservoir_custody;
mod reservoir_open;
pub mod session_workers;
pub mod supervisor;
#[cfg(feature = "test-fixtures")]
pub mod test_custody;
pub mod resident_site;
#[cfg(feature = "moot-site")]
pub mod moot_site;
pub mod resident_services;
pub mod resident_status;
pub mod status_profile;
pub mod custodian_launch;
pub mod custodian_unlock;
pub mod ssh_certificate;
pub mod persona_settings_store;
pub mod settings;
pub mod settings_store;
pub mod sync;
