// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Owner-published controls for surface followers (Turnstone synthesis plan
//! D46: a graph pane publishes its controls).
//!
//! A surface lists the controls that change how it presents itself (its layout
//! mode, say) and a following pane shows them and submits a choice back. This
//! mirrors record actions beside it: the owner stamps its list with a
//! `revision`, the follower echoes the revision it saw, and the owner refuses
//! a submission whose revision is no longer the current one. Added 2026-12-10;
//! additive to v1.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{ContainedSession, RetainedSurfaceSession};

/// What a stale submission is told.
pub const STALE_CONTROLS: &str = "The controls changed. Look at them again.";

/// One option of a choice control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceControlOption {
    pub id: String,
    pub label: String,
}

/// What a control does and what it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurfaceControlKind {
    /// One of several options, with the selected option's id when one is.
    Choice {
        options: Vec<SurfaceControlOption>,
        selected: Option<String>,
    },
    /// On or off.
    Toggle { on: bool },
    /// A plain button.
    Action,
}

/// One control, in plain words. `group` names what it belongs to
/// (for example `layout`); a follower shows one section per group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceControl {
    pub id: String,
    pub label: String,
    pub group: String,
    pub kind: SurfaceControlKind,
}

/// The controls a surface offers right now. `revision` is an opaque token the
/// surface changes whenever the list or any control's state changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceControls {
    pub revision: String,
    pub controls: Vec<SurfaceControl>,
}

/// A follower's use of one control. `value` is an option id for a choice,
/// `on` or `off` for a toggle, and empty for an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceControlSubmission {
    pub revision: String,
    pub id: String,
    pub value: String,
}

/// A submission the surface's own list admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurfaceControlValue {
    Choose(String),
    Set(bool),
    Press,
}

impl SurfaceControls {
    /// Check a submission against this list: the revision must be the current
    /// one, the control one that is offered, and the value one it accepts.
    /// A session calls this on the list it would publish now.
    pub fn admit(
        &self,
        submission: &SurfaceControlSubmission,
    ) -> Result<SurfaceControlValue, String> {
        if submission.revision != self.revision {
            return Err(STALE_CONTROLS.into());
        }
        let control = self
            .controls
            .iter()
            .find(|control| control.id == submission.id)
            .ok_or("That control is no longer offered.")?;
        match (&control.kind, submission.value.as_str()) {
            (SurfaceControlKind::Choice { options, .. }, value) => options
                .iter()
                .any(|option| option.id == value)
                .then(|| SurfaceControlValue::Choose(value.to_owned()))
                .ok_or_else(|| "That option is not offered.".into()),
            (SurfaceControlKind::Toggle { .. }, "on") => Ok(SurfaceControlValue::Set(true)),
            (SurfaceControlKind::Toggle { .. }, "off") => Ok(SurfaceControlValue::Set(false)),
            (SurfaceControlKind::Toggle { .. }, _) => Err("A toggle is set on or off.".into()),
            (SurfaceControlKind::Action, "") => Ok(SurfaceControlValue::Press),
            (SurfaceControlKind::Action, _) => Err("A button takes no value.".into()),
        }
    }
}

impl<S: RetainedSurfaceSession> ContainedSession<S> {
    /// Submit to the wrapped session; a panic retires it like any other call.
    pub(super) fn submit_control_contained(
        &mut self,
        submission: SurfaceControlSubmission,
    ) -> Result<(), String> {
        if self.failed() {
            return Err("The surface is unavailable.".into());
        }
        match catch_unwind(AssertUnwindSafe(|| self.session.submit_control(submission))) {
            Ok(result) => result,
            Err(payload) => {
                self.record("submit_control", payload);
                Err("The surface is unavailable.".into())
            },
        }
    }
}

#[cfg(test)]
mod tests;