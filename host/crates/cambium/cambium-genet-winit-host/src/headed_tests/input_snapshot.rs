// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::cell::Cell;
use std::time::{Duration, Instant};

use cambium::{PointerClick, on_click};

use super::*;

struct App {
    left: u32,
    target_clicks: u32,
    background_clicks: u32,
}

type Child = Box<dyn AnyView<App, (), GenetCtx, GenetElement>>;
type Logic = fn(&App) -> Child;

fn root(app: &App) -> Child {
    Box::new(el(
        "main",
        (
            on_click(
                el("button", "background").attr(
                    "style",
                    "position:absolute;left:20px;top:10px;width:80px;height:40px",
                ),
                |app: &mut App, _: PointerClick| app.background_clicks += 1,
            ),
            on_click(
                el("button", "target").attr(
                    "style",
                    format!(
                        "position:absolute;left:{}px;top:10px;width:80px;height:40px",
                        app.left
                    ),
                ),
                |app: &mut App, _: PointerClick| app.target_clicks += 1,
            ),
        ),
    ))
}

struct Driver {
    host: WinitHost<App, Logic, Child>,
    held: Option<(u64, u64)>,
    accepted: Rc<Cell<Option<(u64, u64)>>>,
    deadline: Instant,
}

impl Driver {
    fn click(&mut self, x: f32) {
        self.host.pointer_moved(x, 20.0);
        self.host.press_left();
        self.host.release();
    }

    fn counts(&self) -> (u32, u32) {
        let app = self.host.s.runner.as_ref().unwrap().state();
        (app.target_clicks, app.background_clicks)
    }

    fn check_promotion(&mut self, event_loop: &dyn ActiveEventLoop) {
        let Some((a, b)) = self.held else { return };
        let sequence = self.host.s.presentation_sequence;
        if sequence == a || self.accepted.get().is_some() {
            return;
        }
        assert_eq!(sequence, b, "the submitted B is now displayed");
        self.click(30.0);
        assert_eq!(self.counts(), (1, 1), "B's old coordinate hits background");
        self.click(170.0);
        assert_eq!(self.counts(), (2, 1), "B's new coordinate hits target");
        self.accepted.set(Some((a, b)));
        event_loop.exit();
    }
}

impl ApplicationHandler for Driver {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.host.can_create_surfaces(event_loop);
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.host.proxy_wake_up(event_loop);
        self.check_promotion(event_loop);
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.host.window_event(event_loop, id, event);
        self.check_promotion(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.host.about_to_wait(event_loop);
        if self.accepted.get().is_some() {
            return;
        }
        let sequence = self.host.s.presentation_sequence;
        let profile = self.host.s.last_frame_profile;
        assert!(
            Instant::now() < self.deadline,
            "native input test stalled at displayed sequence {sequence}, held {:?}, profile {profile:?}",
            self.held
        );
        event_loop.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(25)));

        if self.held.is_some()
            || sequence == 0
            || !profile.is_some_and(|profile| {
                !profile.native_pending
                    && profile
                        .native_work
                        .packet
                        .is_some_and(|packet| packet.proposed_sequence == sequence)
            })
        {
            return;
        }
        self.host
            .s
            .runner
            .as_mut()
            .unwrap()
            .update(|app| app.left = 160);
        let id = self.host.native_window.as_ref().unwrap().id();
        self.host
            .window_event(event_loop, id, WindowEvent::RedrawRequested);
        let pending = self.host.s.last_frame_profile.unwrap();
        assert!(
            pending.native_pending,
            "B is a real pending native submission"
        );
        let b = pending.native_work.packet.unwrap().proposed_sequence;
        assert_eq!(b, sequence + 1);
        assert_eq!(self.host.s.presentation_sequence, sequence);

        // Completion reaches the host on a later UI callback. The same
        // accepted A must route input after B has actually been submitted.
        self.click(30.0);
        assert_eq!(self.counts(), (1, 0), "held B must leave A's target live");
        assert_eq!(self.host.s.presentation_sequence, sequence);
        self.held = Some((sequence, b));
    }
}

#[test]
#[ignore = "headed: opens a window on a GPU"]
fn submitted_snapshot_routes_clicks_only_after_native_promotion() {
    let event_loop = headed_event_loop();
    let state = HostState::new();
    let proxy = event_loop.create_proxy();
    let wake = HostWake::new(
        state.wake_pending.clone(),
        Arc::new(move || {
            proxy.wake_up();
        }),
    );
    let init = |_: &dyn HostWindow, _: &WindowCommands, _: &HostWake| Init {
        state: App {
            left: 20,
            target_clicks: 0,
            background_clicks: 0,
        },
        logic: root as Logic,
        sheet: String::new(),
        fonts: Vec::new(),
        images: Vec::new(),
    };
    let options = HostOptions {
        title: "Cambium native input snapshot test".into(),
        initial_logical_size: (320.0, 200.0),
        ..Default::default()
    };
    let host = Host::new(options, Some(Box::new(init)), inert_hooks(), state, wake);
    let accepted = Rc::new(Cell::new(None));
    event_loop
        .run_app(Box::new(Driver {
            host: WinitHost::new(host),
            held: None,
            accepted: accepted.clone(),
            deadline: Instant::now() + Duration::from_secs(12),
        }))
        .expect("the event loop ran");
    let (a, b) = accepted.get().expect("both native frames were accepted");
    eprintln!("[headed] accepted A={a} B={b}, clicks target=2 background=1");
}
