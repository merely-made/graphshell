// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The contract's types and the WIT's, whichever host carried the call: wasmtime's here, or
//! a web worker's, whose JSON the WIT types read and write.

use crate::{
    BlockInput, Change, Claim, Command, CommandKind, Example, Field, GuestView, Row, RunResult,
    ViewAsk, ViewMode, wit,
};
use graphshell_endpoint::values::{Convert, size};
use std::collections::BTreeMap;

/// Most bytes of one view, in the component model's value encoding.
pub const MAX_VIEW_BYTES: usize = 1024 * 1024;

/// An attribute list as the map it stands for.
pub fn attrs(list: Vec<wit::Attr>) -> BTreeMap<String, String> {
    list.into_iter().map(|a| (a.key, a.value)).collect()
}

impl From<&BlockInput> for wit::Block {
    fn from(b: &BlockInput) -> Self {
        Self {
            class: b.class.clone(),
            body: b.body.clone(),
            attrs: b
                .attrs
                .iter()
                .map(|(key, value)| wit::Attr {
                    key: key.clone(),
                    value: value.clone(),
                })
                .collect(),
            revision: b.revision.clone(),
            selected: b.selected.clone(),
            pattern: b.pattern.clone(),
        }
    }
}

impl From<&ViewAsk> for wit::ViewAsk {
    fn from(ask: &ViewAsk) -> Self {
        Self {
            mode: ask.mode.clone(),
            width: ask.width,
            selected: ask.selected,
        }
    }
}

impl From<&Change> for wit::Change {
    fn from(c: &Change) -> Self {
        Self {
            index: c.index as u32,
            label: c.label.clone(),
            before: c.before.clone(),
            after: c.after.clone(),
            conflict: c.conflict,
            use_update: c.use_update,
        }
    }
}

impl From<wit::Change> for Change {
    fn from(c: wit::Change) -> Self {
        Self {
            index: c.index as usize,
            label: c.label,
            before: c.before,
            after: c.after,
            conflict: c.conflict,
            use_update: c.use_update,
        }
    }
}

impl From<wit::Row> for Row {
    fn from(r: wit::Row) -> Self {
        Self {
            index: r.index,
            label: r.label,
        }
    }
}

impl From<wit::Field> for Field {
    fn from(f: wit::Field) -> Self {
        Self {
            label: f.label,
            default: f.default,
        }
    }
}

impl From<wit::RunResult> for RunResult {
    fn from(r: wit::RunResult) -> Self {
        match r {
            wit::RunResult::Attrs(list) => Self::Attrs(attrs(list)),
            wit::RunResult::Text(text) => Self::Text(text),
        }
    }
}

impl TryFrom<wit::Claim> for Claim {
    type Error = String;

    /// Refuses a claim of anything but one class.
    fn try_from(c: wit::Claim) -> Result<Self, String> {
        if c.class.is_empty() || c.class.contains(char::is_whitespace) {
            return Err("The adapter must claim one class name".into());
        }
        Ok(Self {
            class: c.class,
            source_key: Some(c.source_key).filter(|k| !k.is_empty()),
            source_versions: c.source_versions,
            pattern: c.pattern.map(Field::from),
            commands: c
                .commands
                .into_iter()
                .map(|c| Command {
                    id: c.id,
                    label: c.label,
                    kind: match c.kind {
                        wit::CommandKind::Choice => CommandKind::Choice,
                        wit::CommandKind::Write => CommandKind::Write,
                        wit::CommandKind::Text => CommandKind::Text,
                    },
                    arg: c.arg.map(Field::from),
                })
                .collect(),
            views: c
                .views
                .into_iter()
                .map(|v| ViewMode {
                    id: v.id,
                    label: v.label,
                })
                .collect(),
            example: c.example.map(|e| Example {
                title: e.title,
                body: e.body,
                attrs: attrs(e.attrs),
            }),
        })
    }
}

impl TryFrom<wit::ViewResult> for GuestView {
    type Error = String;

    /// Refuses a view over [`MAX_VIEW_BYTES`], or a sheet a host should not paint.
    fn try_from(v: wit::ViewResult) -> Result<Self, String> {
        let bytes = size(&v);
        if bytes > MAX_VIEW_BYTES {
            return Err(format!(
                "The view is {bytes} bytes; the cap is {MAX_VIEW_BYTES}"
            ));
        }
        Ok(Self {
            scene: v.scene.convert()?,
            sheet: v.sheet.convert()?,
            width: v.width,
            height: v.height,
            description: v.description,
        })
    }
}
