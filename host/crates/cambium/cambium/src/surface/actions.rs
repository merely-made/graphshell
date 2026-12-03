// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Owner-disclosed record actions for surface followers.

/// An owner-disclosed choice in a record action form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceActionChoice {
    pub value: String,
    pub label: String,
}

/// Input accepted by a record action field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurfaceActionInput {
    Choice(Vec<SurfaceActionChoice>),
    Text { max_bytes: usize },
}

/// A field and the input the owner permits for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceActionField {
    pub name: String,
    pub label: String,
    pub description: String,
    pub required: bool,
    pub input: SurfaceActionInput,
}

/// A record action advertised by the owning surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceActionOffer {
    pub id: String,
    pub label: String,
    pub explanation: String,
    pub submit_label: String,
    pub fields: Vec<SurfaceActionField>,
}

/// A snapshot of actions for one particular view of a record.
///
/// `target` is an opaque, surface-issued admission token. The surface must
/// reject it after any relevant record, owner, session or view change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceActions {
    pub target: String,
    pub offers: Vec<SurfaceActionOffer>,
    /// Owner or transport status for the last submission.
    pub status: String,
}

/// A follower's selections. The surface validates all values and authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceActionSubmission {
    pub target: String,
    pub action: String,
    pub values: Vec<(String, String)>,
}
