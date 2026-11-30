// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cambium::{AnyView, GenetCtx, GenetElement, Keyed, custom_leaf, el};
use cambium_genet_winit_host::{Harness, Init, inert_hooks};
use sprigging::{ColorF, Leaf, PaintCx, Path, Size, SizeHint, round_stroke};

const SPARKLINE: u64 = 42;

#[derive(Default)]
struct App {
    mounted: bool,
}

type Child = Box<dyn AnyView<App, (), GenetCtx, GenetElement>>;
type Logic = fn(&App) -> Child;

fn view(app: &App) -> Child {
    let children = if app.mounted {
        vec![(
            SPARKLINE,
            custom_leaf::<App, ()>(SPARKLINE, 1, 1).attr(
                "style",
                "display:block;width:50vw;height:32px;box-sizing:border-box;padding:4px;border:2px solid black",
            ),
        )]
    } else {
        Vec::new()
    };
    Box::new(el("div", Keyed::new(children)))
}

struct Sparkline(Rc<RefCell<Vec<Size>>>);

impl Leaf for Sparkline {
    fn measure(&mut self, _: SizeHint, _: SizeHint) -> Size {
        Size {
            width: 1.0,
            height: 1.0,
        }
    }

    fn paint(&mut self, cx: &mut PaintCx<'_>) {
        let size = cx.size();
        self.0.borrow_mut().push(size);
        cx.stroke_path(
            Path::polyline(&[
                (1.0, size.height - 1.0),
                (size.width / 2.0, 1.0),
                (size.width - 1.0, size.height / 2.0),
            ]),
            round_stroke(ColorF::new(0.0, 0.0, 1.0, 1.0), 1.0),
        );
    }

    fn paint_dirty(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
enum Change {
    Register,
    Mount(bool),
}

#[test]
fn keyed_sparkline_resumes_geometry_work_only_while_mounted() {
    let paints = Rc::new(RefCell::new(Vec::new()));
    let next_change = Rc::new(Cell::new(None));
    let mut hooks = inert_hooks();
    let frame_paints = paints.clone();
    let frame_change = next_change.clone();
    hooks.frame = Box::new(move |ctx| {
        match frame_change.take() {
            Some(Change::Register) => ctx
                .leaves
                .insert(SPARKLINE, Box::new(Sparkline(frame_paints.clone()))),
            Some(Change::Mount(mounted)) => {
                ctx.runner.update(|app: &mut App| app.mounted = mounted)
            },
            None => {},
        }
        false
    });
    let mut host = Harness::with_hooks(
        Init {
            state: App::default(),
            logic: view as Logic,
            sheet: String::new(),
            fonts: Vec::new(),
            images: Vec::new(),
        },
        hooks,
    );
    let mut frame = |change, width| {
        next_change.set(change);
        host.prepare_frame();
        host.layout_at(width, 240.0);
        let profile = host.relayout_profile();
        (
            profile.layout_work.leaf_geometry_node_visits,
            profile.leaf_repaints,
        )
    };

    assert_eq!(frame(None, 400.0), (0, 0), "leafless open");
    assert_eq!(
        frame(Some(Change::Register), 400.0),
        (0, 0),
        "unmounted registration"
    );

    let (visits, repaints) = frame(Some(Change::Mount(true)), 400.0);
    assert!(visits > 0);
    assert_eq!(repaints, 1);
    assert_eq!(frame(None, 600.0), (visits, 1), "viewport resize");

    assert_eq!(frame(Some(Change::Mount(false)), 600.0), (0, 0), "unmount");
    assert_eq!(
        frame(None, 600.0),
        (0, 0),
        "still registered without a slot"
    );
    assert_eq!(
        paints.borrow().as_slice(),
        [
            Size {
                width: 188.0,
                height: 20.0,
            },
            Size {
                width: 288.0,
                height: 20.0,
            },
        ],
    );
}
