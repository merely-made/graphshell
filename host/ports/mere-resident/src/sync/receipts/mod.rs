pub mod card;
pub mod ingest;
pub mod intake;
pub mod manifest;

pub use card::{CARD_FACETS, is_receipt, receipt_card};
pub use ingest::{IngestedReceipt, ingest_directory, ingest_manifest};
pub use intake::{
    ClaimedReceipt, InboxEntry, PendingReceipt, captures_in, claim_pending, inbox_dir, pending,
    write_to_inbox,
};
pub use manifest::{
    ADDRESS_PREFIX, FACET_ARTIFACTS, FACET_RUN, ManifestArtifact, ReceiptError, ReceiptManifest,
};

use incipit_session::personal_sync::SyntheticAddressRule;

pub fn sync_facets() -> [&'static str; 2] {
    [FACET_RUN, FACET_ARTIFACTS]
}

pub fn sync_address_rule() -> SyntheticAddressRule {
    SyntheticAddressRule {
        prefix: ADDRESS_PREFIX.to_string(),
        facet: FACET_RUN.to_string(),
        device_scoped: false,
    }
}
