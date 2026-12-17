// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! [`projections`](super::projections) and chirograph's own types.
//!
//! A request or reply that names its session in chirograph has no conversion here: the
//! WIT resource holds the session, so the carrier and the server put it back.

use std::collections::BTreeSet;

use chirograph as d;

use super::convert::{Convert, cases, newtype, record};
use super::projections as w;

newtype!(d::ProjectionSession = String, d::SceneEpoch = u64, d::Revision = u64);

record!(w::ProtocolVersion = d::ProtocolVersion { major, minor });
record!(w::EngineRevision = d::EngineRevision { session, cursor, digest });
record!(w::ProjectionRequest = d::ProjectionRequest { version, session, score });
record!(w::ProjectionOffer = d::ProjectionOffer { label, request });
record!(w::EndpointDescriptor = d::EndpointDescriptor { label, projections });
cases!(w::PresentationCapability = d::PresentationCapability {
    NativeGlyph, PortableCard, Image, EditableText
});
cases!(w::SessionStatus = d::SessionStatus { Live, Stale, Disconnected, Expired, Revoked });
record!(w::SessionOpen = d::SessionOpen { version, capabilities });
record!(w::SessionOpened = d::SessionOpened { version, descriptor, status, expires_at_ms });
record!(w::RetainedLimits = d::RetainedPagesLimits {
    max_pages, max_bytes, max_versions, max_links
});
record!(w::RetainedVersion = d::RetainedVersionWire { version, text });
record!(w::RetainedPage = d::RetainedPageWire { id, address, title, current, versions });
record!(w::RetainedLink = d::RetainedLinkWire { from, to, label });
record!(w::UnretainedPage = d::RetainedUnretainedWire { id, address, title });
record!(w::RetainedTruncation = d::RetainedTruncation {
    pages_omitted, versions_omitted, links_omitted
});

impl Convert<w::ContentHash> for d::ContentHash {
    fn convert(self) -> Result<w::ContentHash, String> {
        let word = |i: usize| {
            let mut bytes = [0; 8];
            bytes.copy_from_slice(&self.0[i * 8..][..8]);
            u64::from_le_bytes(bytes)
        };
        Ok(w::ContentHash {
            a: word(0),
            b: word(1),
            c: word(2),
            d: word(3),
        })
    }
}

impl Convert<d::ContentHash> for w::ContentHash {
    fn convert(self) -> Result<d::ContentHash, String> {
        let mut bytes = [0; 32];
        for (slot, word) in bytes
            .chunks_exact_mut(8)
            .zip([self.a, self.b, self.c, self.d])
        {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        Ok(d::ContentHash(bytes))
    }
}

impl Convert<Vec<w::PresentationCapability>> for d::CapabilityProfile {
    fn convert(self) -> Result<Vec<w::PresentationCapability>, String> {
        self.capabilities
            .into_iter()
            .map(Convert::convert)
            .collect()
    }
}

impl Convert<d::CapabilityProfile> for Vec<w::PresentationCapability> {
    fn convert(self) -> Result<d::CapabilityProfile, String> {
        let capabilities: Result<BTreeSet<_>, _> = self.into_iter().map(Convert::convert).collect();
        Ok(d::CapabilityProfile {
            capabilities: capabilities?,
        })
    }
}

impl Convert<w::RetainedKeeping> for d::RetainedKeeping {
    fn convert(self) -> Result<w::RetainedKeeping, String> {
        Ok(match self {
            Self::Off => w::RetainedKeeping::Off,
            Self::On => w::RetainedKeeping::On,
            Self::Paused { reason } => w::RetainedKeeping::Paused(reason),
        })
    }
}

impl Convert<d::RetainedKeeping> for w::RetainedKeeping {
    fn convert(self) -> Result<d::RetainedKeeping, String> {
        Ok(match self {
            Self::Off => d::RetainedKeeping::Off,
            Self::On => d::RetainedKeeping::On,
            Self::Paused(reason) => d::RetainedKeeping::Paused { reason },
        })
    }
}

impl Convert<w::IntentResult> for d::IntentResult {
    fn convert(self) -> Result<w::IntentResult, String> {
        Ok(match self {
            Self::Accepted => w::IntentResult::Accepted,
            Self::Rejected { reason } => w::IntentResult::Rejected(reason),
            Self::Stale {
                current_epoch,
                current_revision,
                current_engine_revision,
            } => w::IntentResult::Stale(w::StaleAt {
                epoch: current_epoch.0,
                revision: current_revision.0,
                engine_revision: current_engine_revision.convert()?,
            }),
        })
    }
}

impl Convert<d::IntentResult> for w::IntentResult {
    fn convert(self) -> Result<d::IntentResult, String> {
        Ok(match self {
            Self::Accepted => d::IntentResult::Accepted,
            Self::Rejected(reason) => d::IntentResult::Rejected { reason },
            Self::Stale(at) => d::IntentResult::Stale {
                current_epoch: d::SceneEpoch(at.epoch),
                current_revision: d::Revision(at.revision),
                current_engine_revision: at.engine_revision.convert()?,
            },
        })
    }
}
