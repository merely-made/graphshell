// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Explicit domain media on an admitted mere route. Uploads are local to the
//! connection. A finished upload returns its immutable reference as card media;
//! the application includes that reference in its validated graph edit.

pub use catchment::MereBlobRef;
use serde::{Deserialize, Serialize};

pub const MERE_MEDIA: &str = "djinn.mere/v1/media";
pub const MEDIA_INTENT: &str = "mere.media.call";
pub const MEDIA_SCHEMA: &str = "mere.media/v1";

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum MediaCall {
    Begin {
        bytes: u64,
        digest: [u8; 32],
    },
    Part {
        offset: u64,
        #[serde(with = "serde_bytes")]
        bytes: Vec<u8>,
    },
    Finish,
    Open {
        reference: MereBlobRef,
    },
}
