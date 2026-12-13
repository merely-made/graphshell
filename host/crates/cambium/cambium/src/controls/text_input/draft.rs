/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::Arc;

use super::TextInput;

impl TextInput {
    /// Optional opaque draft state owned by the caller. A missing state and
    /// explicitly empty state are different values.
    pub fn draft_facets(&self) -> Option<&Arc<[u8]>> {
        self.draft_facets.as_ref()
    }

    /// Replace the committed text and facets in a single undo step. This can
    /// be a facet-only edit. The selection is preserved, clamped to grapheme
    /// boundaries when the text changes; undo restores its original affinity.
    /// A no-op leaves both the journal and its current typing group alone.
    ///
    /// Refuses to discard live IME preedit or bypass a caller-owned journal
    /// (command recording mode).
    pub fn replace_draft(
        &mut self,
        text: String,
        facets: Option<Arc<[u8]>>,
    ) -> Result<bool, &'static str> {
        if self.composition.is_some() {
            return Err("Finish the current text composition first");
        }
        if self.log.is_some() {
            return Err("The host owns this text field's undo history");
        }
        if self.text == text && self.draft_facets == facets {
            return Ok(false);
        }
        self.history.break_coalesce();
        let changed = self.apply_committed_edit(false, move |input| {
            if input.text != text {
                let selection = input.caret_selection();
                input.text = text;
                input.set_caret_selection(selection);
            }
            input.draft_facets = facets;
            input.clear_ghost();
            input.reset_goal();
        });
        self.history.break_coalesce();
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CaretAffinity, CaretPosition, CaretSelection, TextCommand};

    #[test]
    fn opening_saved_facets_does_not_create_an_undo_step() {
        let facets = Some(Arc::from(&b"saved"[..]));
        let mut input = TextInput::new_draft("original", facets.clone());
        assert_eq!(input.draft_facets(), facets.as_ref());
        assert!(!input.apply(TextCommand::Undo));
        assert!(input.replace_draft("original".into(), None).unwrap());
        assert!(input.apply(TextCommand::Undo));
        assert_eq!(input.draft_facets(), facets.as_ref());
        assert!(!input.can_undo());
    }

    #[test]
    fn facet_only_edit_distinguishes_explicit_empty_and_preserves_redo_on_noop() {
        let mut input = TextInput::new("same");
        let facets = Some(Arc::from(&b""[..]));
        assert_eq!(input.replace_draft("same".into(), facets.clone()), Ok(true));
        assert!(input.apply(TextCommand::Undo));
        assert_eq!(input.draft_facets(), None);
        assert_eq!(input.replace_draft("same".into(), None), Ok(false));
        assert!(input.apply(TextCommand::Redo));
        assert_eq!(input.draft_facets(), facets.as_ref());
        assert_eq!(input.text(), "same");
    }

    #[test]
    fn restored_draft_is_one_step_between_typing_with_selection_preserved() {
        let mut input = TextInput::new("a");
        input.apply(TextCommand::Insert("bc".into()));
        let selection = CaretSelection {
            anchor: CaretPosition {
                byte: 3,
                affinity: CaretAffinity::Upstream,
            },
            focus: CaretPosition {
                byte: 1,
                affinity: CaretAffinity::Downstream,
            },
        };
        input.set_caret_selection(selection);
        let facets = Some(Arc::from(&b"owned"[..]));
        input.replace_draft("🍂".into(), facets.clone()).unwrap();
        let restored_selection = input.caret_selection();
        assert_eq!(restored_selection.anchor.byte, 0);
        assert_eq!(restored_selection.anchor.affinity, CaretAffinity::Upstream);
        input.apply(TextCommand::Insert("x".into()));
        assert!(input.apply(TextCommand::Undo));
        assert_eq!(input.caret_selection(), restored_selection);
        assert_eq!(input.draft_facets(), facets.as_ref());
        assert!(input.apply(TextCommand::Undo));
        assert_eq!(input.text(), "abc");
        assert_eq!(input.draft_facets(), None);
        assert_eq!(input.caret_selection(), selection);
        assert!(input.apply(TextCommand::Undo));
        assert_eq!(input.text(), "a");
        assert!(input.apply(TextCommand::Redo));
        assert!(input.apply(TextCommand::Redo));
        assert_eq!(input.text(), "🍂");
        assert_eq!(input.draft_facets(), facets.as_ref());
    }

    #[test]
    fn composition_and_external_command_journal_refuse_draft_replacement() {
        let mut input = TextInput::new("live");
        input.set_preedit("pending");
        assert!(input.replace_draft("kept".into(), None).is_err());
        assert_eq!(input.composition.as_ref().unwrap().text, "pending");
        input.clear_preedit();
        input.record_commands(true);
        assert!(input.replace_draft("kept".into(), None).is_err());
        assert_eq!(input.text(), "live");
        assert!(!input.can_undo());
        assert!(!input.has_commands());
    }
}
