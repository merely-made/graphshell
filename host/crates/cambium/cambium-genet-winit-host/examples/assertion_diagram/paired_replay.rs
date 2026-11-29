// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::path::Path;

use genet_scripted_dom::{NodeId, ScriptedDom};
use layout_dom_api::{LayoutDom, LocalName, Namespace};

use super::{
    Context, PendingCapture, find_key, finish_capture, queue_click, queue_wire_click,
    request_capture, retained_rect, sources, verify_geometry,
};

const QUOTES: usize = 1;
const PROOF: &str = "source-proof";
const INDEX: &str = "source-index";

pub(super) struct PairedReplay {
    step: Step,
}

enum Step {
    Start,
    Quotes,
    ShareB,
    Alternate,
    Original,
    RestoreWire,
    ShareA,
    EditorialRecord,
    ReopenQuote,
    Final,
    Capture(PendingCapture),
}

impl PairedReplay {
    pub(super) fn new() -> Self {
        Self { step: Step::Start }
    }

    pub(super) fn advance(
        &mut self,
        ctx: &mut Context<'_>,
        screenshot: &Path,
    ) -> Result<bool, String> {
        if let Step::Capture(pending) = &self.step {
            return finish_capture(pending, screenshot, || {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("B"))
            });
        }

        if ctx.presentation.is_none() {
            return Ok(false);
        }

        self.step = match self.step {
            Step::Start => {
                verify_geometry(ctx, retained_rect(ctx, "assertion-diagram")?)?;
                verify_wire(ctx, false)?;
                verify_passage(ctx, None)?;
                verify_members(ctx, None)?;
                click_quotes(ctx)?;
                Step::Quotes
            },
            Step::Quotes => {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, None)?;
                click_key(ctx, "share-B")?;
                Step::ShareB
            },
            Step::ShareB => {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("B"))?;
                click_key(ctx, INDEX)?;
                Step::Alternate
            },
            Step::Alternate => {
                verify_wire(ctx, false)?;
                verify_passage(ctx, Some(INDEX))?;
                verify_members(ctx, Some("B"))?;
                click_key(ctx, PROOF)?;
                Step::Original
            },
            Step::Original => {
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("B"))?;
                click_quotes(ctx)?;
                Step::RestoreWire
            },
            Step::RestoreWire => {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("B"))?;
                click_key(ctx, "share-A")?;
                Step::ShareA
            },
            Step::ShareA => {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("A"))?;
                click_key(ctx, "editor-note")?;
                Step::EditorialRecord
            },
            Step::EditorialRecord => {
                verify_wire(ctx, false)?;
                verify_passage(ctx, Some("editor-note"))?;
                verify_members(ctx, Some("A"))?;
                click_quotes(ctx)?;
                Step::ReopenQuote
            },
            Step::ReopenQuote => {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("A"))?;
                click_key(ctx, "share-B")?;
                Step::Final
            },
            Step::Final => {
                verify_wire(ctx, true)?;
                verify_passage(ctx, Some(PROOF))?;
                verify_members(ctx, Some("B"))?;
                Step::Capture(request_capture(ctx))
            },
            Step::Capture(_) => unreachable!("capture handled before replay steps"),
        };
        Ok(false)
    }
}

fn click_quotes(ctx: &mut Context<'_>) -> Result<(), String> {
    let frame = retained_rect(ctx, "assertion-diagram")?;
    queue_wire_click(ctx, frame, QUOTES);
    Ok(())
}

fn click_key(ctx: &mut Context<'_>, key: &str) -> Result<(), String> {
    let dom = ctx.runner.dom();
    let dom = dom.borrow();
    let node = find_key(&dom, dom.document(), key).ok_or_else(|| format!("missing {key}"))?;
    let (x, y, w, h) = visible_rect(ctx, node, key)?;
    let point = (x + w * 0.5, y + h * 0.5);
    println!("click {key} at ({:.1}, {:.1})", point.0, point.1);
    queue_click(ctx, point);
    Ok(())
}

fn verify_wire(ctx: &Context<'_>, active: bool) -> Result<(), String> {
    let state = ctx.runner.state();
    let quote = state
        .diagram
        .edges
        .get(QUOTES)
        .filter(|edge| edge.label == "quotes")
        .ok_or("missing the fixture's quotes wire")?;
    let expected = active.then_some(quote.id.as_str());
    if state.selected.as_deref() == expected {
        Ok(())
    } else {
        Err(format!(
            "expected selected assertion {expected:?}, got {:?}",
            state.selected
        ))
    }
}

fn verify_passage(ctx: &Context<'_>, expected: Option<&str>) -> Result<(), String> {
    let opened = ctx.runner.state().opened_record;
    if opened != expected {
        return Err(format!(
            "expected opened record {expected:?}, got {opened:?}"
        ));
    }
    let dom = ctx.runner.dom();
    let dom = dom.borrow();
    let reader =
        find_key(&dom, dom.document(), "passage-reader").ok_or("missing passage reader")?;
    visible_rect(ctx, reader, "passage-reader")?;
    let mark = find_key(&dom, reader, "passage-highlight");
    let Some(expected) = expected else {
        return if mark.is_none() {
            Ok(())
        } else {
            Err("unexpected passage highlight".into())
        };
    };
    let record = sources::record(expected).ok_or_else(|| format!("unknown record {expected}"))?;
    let (before, literal, after) = sources::resolve(record)
        .ok_or_else(|| format!("record {expected} has no source passage"))?;
    let mark = mark.ok_or_else(|| format!("missing highlight for {expected}"))?;
    visible_rect(ctx, mark, "passage-highlight")?;
    if text(&dom, mark) != literal
        || !text(&dom, reader).contains(&[before, literal, after].concat())
    {
        return Err(format!(
            "rendered reader differs from the source for {expected}"
        ));
    }
    println!(
        "reader {} opened {expected} and highlighted {literal:?}",
        record.source
    );
    Ok(())
}

fn verify_members(ctx: &Context<'_>, expected: Option<&str>) -> Result<(), String> {
    let share = ctx.runner.state().selected_share;
    if share != expected {
        return Err(format!(
            "expected selected share {expected:?}, got {share:?}"
        ));
    }
    let dom = ctx.runner.dom();
    let dom = dom.borrow();
    let panel =
        find_key(&dom, dom.document(), "share-members").ok_or("missing share member panel")?;
    visible_rect(ctx, panel, "share-members")?;
    let mut actual = Vec::new();
    walk(&dom, panel, &mut |node| {
        if node != panel
            && let Some(key) = data_key(&dom, node)
        {
            actual.push((key, node));
        }
    });
    actual.sort_unstable_by_key(|&(key, _)| key);
    let mut wanted: Vec<_> = match expected {
        Some(source) => sources::RECORDS
            .iter()
            .filter(|record| record.source == source)
            .map(|record| record.id)
            .collect(),
        None => vec!["share-members-empty"],
    };
    wanted.sort_unstable();
    if !actual
        .iter()
        .map(|&(key, _)| key)
        .eq(wanted.iter().copied())
    {
        let keys: Vec<_> = actual.iter().map(|&(key, _)| key).collect();
        return Err(format!(
            "share {expected:?} rendered {keys:?}, expected {wanted:?}"
        ));
    }
    for (key, node) in actual {
        visible_rect(ctx, node, key)?;
        if let Some(record) = sources::record(key) {
            let pressed = if ctx.runner.state().opened_record == Some(key) {
                "true"
            } else {
                "false"
            };
            if text(&dom, node) != format!("{}{}", record.label, record.id)
                || attribute(&dom, node, "aria-pressed") != Some(pressed)
            {
                return Err(format!(
                    "share member {key} rendered the wrong label or selection"
                ));
            }
        }
    }
    if let Some(source) = expected {
        println!(
            "share {source} rendered only {} of {} records {wanted:?}",
            wanted.len(),
            sources::RECORDS.len()
        );
    }
    Ok(())
}

fn visible_rect(ctx: &Context<'_>, node: NodeId, key: &str) -> Result<super::Rect, String> {
    ctx.visible_rect(node)
        .filter(|rect| rect.2 > 0.0 && rect.3 > 0.0)
        .ok_or_else(|| format!("{key} has no visible retained box"))
}

fn data_key(dom: &ScriptedDom, node: NodeId) -> Option<&str> {
    attribute(dom, node, "data-key")
}

fn attribute<'a>(dom: &'a ScriptedDom, node: NodeId, name: &str) -> Option<&'a str> {
    dom.attribute(node, &Namespace::from(""), &LocalName::from(name))
}

fn walk(dom: &ScriptedDom, node: NodeId, visit: &mut impl FnMut(NodeId)) {
    visit(node);
    for child in dom.dom_children(node) {
        walk(dom, child, visit);
    }
}

fn text(dom: &ScriptedDom, node: NodeId) -> String {
    let mut text = String::new();
    walk(dom, node, &mut |child| {
        if let Some(run) = dom.text(child) {
            text.push_str(run);
        }
    });
    text
}
