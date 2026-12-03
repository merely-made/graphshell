//! The single-process integration tests as one harness (long-runs D28): one
//! test executable instead of one per file. Files that launch their own
//! executable as a child stay in `tests/` as their own targets.

mod app_projection_offers;
mod application_consent;
mod authority_guest;
mod blob_door;
mod carriage_commissioning;
mod custodian_client;
mod custodian_resident;
mod custody_route;
mod cxf_import;
mod declared_applications;
mod device_directory;
mod device_directory_two_instance;
mod distillery_chronicle_route;
mod distillery_lane;
mod distillery_trainer;
mod distillery_trainer_gpu;
mod domain_registry;
mod embedding_recall;
mod inference_automatic;
mod inference_gpu_reclaim;
mod inference_route;
mod keeper_endpoint;
mod lock_agent;
mod locked_restart;
mod mdns_first_contact_two_instance;
mod native_confirmation_windows;
mod passphrase_change;
mod pre_p4_policy_file;
mod published_site;
mod quarantine_review;
mod resident_tasks;
mod residue_verdict_classifier;
mod vault_lock_doors;
