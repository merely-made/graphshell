// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Two native views of the same sample sources. Open a quotation or inspect a source's share of the passage records.
//!
//! `cargo run -p cambium-desktop --example assertion_diagram -- --font 24`
//!
//! Append `--paired-replay <new.png>` to exercise both views and capture the final
//! presented frame. `--replay <new.png>` still runs the original wire-only control.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use cambium::{AnyView, GenetCtx, GenetElement};
use cambium_genet_winit_host::{
    AppCtx, CaptureFrame, HostHooks, HostOptions, HostPointer, Init, run,
};
use genet_scripted_dom::{NodeId, ScriptedDom};
use layout_dom_api::{LayoutDom, LocalName, Namespace};

#[path = "assertion_diagram/model.rs"]
mod model;
#[path = "assertion_diagram/paired_replay.rs"]
mod paired_replay;
#[path = "assertion_diagram/partition.rs"]
mod partition;
#[path = "assertion_diagram/sources.rs"]
mod sources;
#[path = "assertion_diagram/state.rs"]
mod state;
#[path = "assertion_diagram/view.rs"]
mod view;

use state::State;

type Child = Box<dyn AnyView<State, (), GenetCtx, GenetElement>>;
type Logic = fn(&State) -> Child;
type Context<'a> = AppCtx<'a, State, Logic, Child>;
type Rect = (f32, f32, f32, f32);

fn root(state: &State) -> Child {
    Box::new(view::paired(state))
}

fn wires(state: &State) -> Child {
    Box::new(view::view(state))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut font_px = 14.0;
    let mut screenshot = None;
    let mut paired = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--font" => match args.next().as_deref() {
                Some("14") => font_px = 14.0,
                Some("24") => font_px = 24.0,
                _ => return Err("--font expects 14 or 24".into()),
            },
            "--replay" | "--paired-replay" if screenshot.is_none() => {
                paired = arg == "--paired-replay";
                let path = PathBuf::from(args.next().ok_or("replay expects a new PNG path")?);
                if path.exists() {
                    return Err(format!(
                        "replay capture already exists at {}",
                        path.display()
                    ));
                }
                screenshot = Some(path);
            },
            _ => return Err(format!("unknown argument {arg:?}")),
        }
    }

    let state = State::new(font_px)?;
    let (size, logic, title) = if paired {
        (
            (
                state.diagram.width as f32 + 406.,
                state.diagram.height as f32 + 368.,
            ),
            root as Logic,
            "Graphshell source swatches",
        )
    } else {
        (
            (
                state.diagram.width as f32 + 48.,
                state.diagram.height as f32 + 146.,
            ),
            wires as Logic,
            "Graphshell assertion diagram",
        )
    };
    let options = HostOptions {
        title: title.into(),
        initial_logical_size: (f64::from(size.0), f64::from(size.1)),
        fit_design: Some(size),
        ..HostOptions::default()
    };

    let replay = screenshot.is_some();
    let mut hooks = HostHooks::<State, Logic, Child>::inert();
    let mut painted_selection = None;
    hooks.frame = Box::new(move |ctx| {
        if !ctx.leaves.contains(&view::LEAF_KEY) || painted_selection != ctx.runner.state().selected
        {
            ctx.leaves.insert(
                view::LEAF_KEY,
                Box::new(view::paint_leaf(ctx.runner.state())),
            );
            painted_selection.clone_from(&ctx.runner.state().selected);
        }
        replay
    });

    let completion = Rc::new(RefCell::new(None));
    if let Some(screenshot) = screenshot {
        let started = Instant::now();
        let result = completion.clone();
        let mut step = if paired {
            ReplayStep::Paired(paired_replay::PairedReplay::new())
        } else {
            ReplayStep::Measure
        };
        hooks.after_frame = Box::new(move |ctx| {
            let outcome = if started.elapsed() >= Duration::from_secs(30) {
                Err(format!("timed out at {}", step.name()))
            } else {
                step.advance(ctx, &screenshot)
            };
            let outcome = match outcome {
                Ok(false) => return,
                Ok(true) => Ok(()),
                Err(why) => Err(why),
            };
            *result.borrow_mut() = Some(outcome);
            *ctx.close = true;
        });
    }

    run(
        options,
        move |_, _, _| Init {
            state,
            logic,
            sheet: view::stylesheet(),
            fonts: Vec::new(),
            images: Vec::new(),
        },
        hooks,
    )
    .map_err(|error| error.to_string())?;
    if replay {
        return completion
            .borrow_mut()
            .take()
            .unwrap_or_else(|| Err("replay closed before capture".into()));
    }
    Ok(())
}

type PendingCapture = Rc<RefCell<Option<Result<CaptureFrame, String>>>>;

fn request_capture(ctx: &mut Context<'_>) -> PendingCapture {
    let pending = Rc::new(RefCell::new(None));
    let result = pending.clone();
    *ctx.capture = Some(Box::new(move |capture| {
        *result.borrow_mut() = Some(capture.map_err(|why| why.to_string()));
    }));
    pending
}

fn finish_capture(
    pending: &PendingCapture,
    path: &std::path::Path,
    verify: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let mut pending = pending.borrow_mut();
    let Some(capture) = pending.as_mut() else {
        return Ok(false);
    };
    let Some(result) = capture.as_mut().map_err(|why| why.clone())?.poll() else {
        return Ok(false);
    };
    let (stamp, frame) = result.map_err(|why| why.to_string())?;
    verify()?;
    mandrake::write_png(path, &frame)?;
    println!(
        "captured {}x{} at presentation {}",
        frame.width, frame.height, stamp.sequence
    );
    println!("saved {}", path.display());
    Ok(true)
}

enum ReplayStep {
    Paired(paired_replay::PairedReplay),
    Measure,
    VerifyBlank,
    VerifyWire(usize),
    Capture {
        pending: PendingCapture,
        expected: String,
    },
}

impl ReplayStep {
    fn name(&self) -> &'static str {
        match self {
            Self::Paired(_) => "paired source replay",
            Self::Measure => "initial presentation",
            Self::VerifyBlank => "blank pointer control",
            Self::VerifyWire(_) => "assertion pointer activation",
            Self::Capture { .. } => "presented frame readback",
        }
    }

    fn advance(
        &mut self,
        ctx: &mut Context<'_>,
        screenshot: &std::path::Path,
    ) -> Result<bool, String> {
        if let Self::Paired(replay) = self {
            return replay.advance(ctx, screenshot);
        }
        if let Self::Capture { pending, expected } = self {
            return finish_capture(pending, screenshot, || {
                if ctx.runner.state().selected.as_deref() != Some(expected.as_str()) {
                    return Err(format!(
                        "selection changed while capturing assertion {expected}"
                    ));
                }
                Ok(())
            });
        }

        if ctx.presentation.is_none() {
            return Ok(false);
        }
        let diagram_rect = retained_rect(ctx, "assertion-diagram")?;
        let selected = ctx.runner.state().selected.as_deref();
        match *self {
            Self::Measure => {
                verify_geometry(ctx, diagram_rect)?;
                queue_click(ctx, (diagram_rect.0 + 3.0, diagram_rect.1 + 3.0));
                *self = Self::VerifyBlank;
            },
            Self::VerifyBlank => {
                if let Some(wrong) = selected {
                    return Err(format!("blank point selected assertion {wrong}"));
                }
                println!("blank pointer control left selection empty");
                queue_wire_click(ctx, diagram_rect, 0);
                *self = Self::VerifyWire(0);
            },
            Self::VerifyWire(step) => {
                let diagram = &ctx.runner.state().diagram;
                let edge = &diagram.edges[step % diagram.edges.len()];
                let expected = edge.id.as_str();
                if selected != Some(expected) {
                    return Err(format!("wire {expected} resolved as {selected:?}"));
                }
                println!("{} selected assertion {expected}", edge.label);
                if step + 1 < 2 * diagram.edges.len() {
                    queue_wire_click(ctx, diagram_rect, step + 1);
                    *self = Self::VerifyWire(step + 1);
                } else {
                    let expected = expected.to_owned();
                    *self = Self::Capture {
                        pending: request_capture(ctx),
                        expected,
                    };
                }
            },
            Self::Paired(_) | Self::Capture { .. } => unreachable!("handled above"),
        }
        Ok(false)
    }
}

fn find_key(dom: &ScriptedDom, node: NodeId, key: &str) -> Option<NodeId> {
    if dom.attribute(node, &Namespace::from(""), &LocalName::from("data-key")) == Some(key) {
        return Some(node);
    }
    dom.dom_children(node)
        .find_map(|child| find_key(dom, child, key))
}

fn retained_rect(ctx: &Context<'_>, key: &str) -> Result<Rect, String> {
    let dom = ctx.runner.dom();
    let dom = dom.borrow();
    let node = find_key(&dom, dom.document(), key);
    node.and_then(|node| ctx.painted_rect(node))
        .ok_or_else(|| format!("no retained box for {key}"))
}

fn verify_geometry(ctx: &Context<'_>, frame: Rect) -> Result<(), String> {
    let diagram = &ctx.runner.state().diagram;
    println!(
        "font {} px, diagram {}x{}",
        diagram.font_px, frame.2, frame.3
    );
    verify_rect(
        "diagram",
        [frame.2, frame.3],
        [diagram.width as f32, diagram.height as f32],
    )?;
    for node in &diagram.nodes {
        let (x, y, w, h) = retained_rect(ctx, &node.id)?;
        let actual = [x - frame.0, y - frame.1, w, h];
        println!(
            "node {} retained box {actual:?}, {} lines",
            node.id,
            node.lines.len()
        );
        verify_rect(&node.id, actual, node.rect)?;
    }
    Ok(())
}

fn verify_rect<const N: usize>(
    key: &str,
    actual: [f32; N],
    expected: [f32; N],
) -> Result<(), String> {
    if actual
        .iter()
        .zip(expected)
        .all(|(actual, expected)| (actual - expected).abs() <= 0.5)
    {
        Ok(())
    } else {
        Err(format!(
            "{key} retained geometry {actual:?} differs from {expected:?}"
        ))
    }
}

fn queue_wire_click(ctx: &mut Context<'_>, frame: Rect, step: usize) {
    // Alternate assertions, first on exposed wire, then directly on the captions.
    let edges = &ctx.runner.state().diagram.edges;
    let edge = &edges[step % edges.len()];
    let (part, (x, y)) = if step < edges.len() {
        let [_, left, right, _] = edge.route;
        ("wire", (left.0 + 0.25 * (right.0 - left.0), left.1))
    } else {
        ("caption", edge.label_at)
    };
    let (x, y) = (frame.0 + x, frame.1 + y);
    println!("click {} {part} at ({x:.1}, {y:.1})", edge.label);
    queue_click(ctx, (x, y));
}

fn queue_click(ctx: &mut Context<'_>, (x, y): (f32, f32)) {
    ctx.pointer.extend([
        HostPointer::Moved(x, y),
        HostPointer::Press(x, y),
        HostPointer::Release(x, y),
    ]);
}
