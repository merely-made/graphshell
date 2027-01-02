//! The native Cambium host mounts the same list that an app embeds. Drive
//! its retained buttons and pointer capture, not a mock event source.
use super::{Change, Data, Position, Uuid};
use cambium::{PointerClick, PointerEvent, PointerPhase, TitleBarSlot, button, el};
use cambium_genet_winit_host::{HostHooks, HostOptions, Init, inert_hooks};
use genet_scripted_dom::{NodeId, ScriptedDom};
use layout_dom_api::LayoutDom;
use mere_places::shared::{self, Action, List, Row};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{OnceLock, mpsc},
};

type Child = TitleBarSlot<State>;
type Logic = fn(&State) -> Child;
type Hooks = HostHooks<State, Logic, Child>;
#[derive(Default)]
struct State {
    data: Option<Data>,
    sharing: bool,
    viewport: bool,
    following: bool,
    top: usize,
    selected: Option<Uuid>,
    cursor: Option<(Uuid, u16, u16)>,
    changes: Vec<Change>,
}

impl State {
    fn visible(&self) -> Option<Position> {
        (self.sharing || self.viewport).then(|| Position {
            cursor: self.cursor.filter(|_| self.sharing),
            selected: self.selected.filter(|_| self.sharing),
            top: self
                .data
                .as_ref()
                .and_then(|d| d.nodes.get(self.top))
                .filter(|_| self.viewport)
                .map(|n| n.id),
        })
    }
    fn follow(&mut self) {
        if self.following {
            if let Some(i) = self.data.as_ref().and_then(|data| {
                let id = data.live.people.first()?.1.top?;
                data.nodes.iter().position(|n| n.id == id)
            }) {
                self.top = i;
            } else {
                self.following = false;
            }
        }
    }
    fn act(&mut self, a: Action) {
        let old = self.visible();
        let id = |i: usize| self.data.as_ref().unwrap().nodes[i].id;
        match a {
            Action::Cursor(i, x, y) => self.cursor = Some((id(i), x, y)),
            Action::Select(i) => self.selected = Some(id(i)),
            Action::Page(i) => {
                self.top = i;
                self.following = false;
            },
            Action::Share => {
                self.sharing = !self.sharing;
                self.cursor = None;
            },
            Action::Viewport => self.viewport = !self.viewport,
            Action::Follow(0) => {
                self.following = true;
                self.follow();
            },
            Action::StopFollowing => self.following = false,
            Action::Follow(_) => unreachable!(),
        }
        if self.visible() != old {
            self.changes.push(Change::Show(self.visible()))
        }
    }
}

fn view(s: &State) -> Child {
    let Some(data) = &s.data else {
        return Box::new(el("div", "Connecting to shared view"));
    };
    let mut rows = Vec::new();
    for n in &data.nodes {
        let mut row = Row {
            label: n.title.clone(),
            selected: Some(n.id) == s.selected,
            ..Default::default()
        };
        for (_, p) in &data.live.people {
            if p.selected == Some(n.id) {
                row.others.push("Peer".into());
            }
            if let Some((id, x, y)) = p.cursor
                && id == n.id
            {
                row.marks.push(("Peer".into(), x, y));
            }
        }
        rows.push(row)
    }
    let list = List {
        rows,
        first: s.top,
        sharing: s.sharing,
        viewport: s.viewport,
        follow: s.following.then(|| "Peer".to_string()),
        available: data
            .live
            .people
            .iter()
            .enumerate()
            .filter(|(_, (_, p))| p.top.is_some())
            .map(|(i, _)| (i, "Peer".to_string()))
            .collect(),
    };
    let mut contents: Vec<Child> = vec![
        Box::new(el(
            "h1",
            if data.live.items_only {
                "Invited items"
            } else {
                "Shared Map"
            },
        )),
        shared::view(list, State::act),
    ];
    if data.live.items_only {
        if let Some(item) = s.selected {
            contents.push(Box::new(button(
                "Suggest title: Reviewed",
                move |s: &mut State, _| {
                    s.changes.push(Change::Suggest {
                        item,
                        title: "Reviewed".into(),
                    });
                },
            )));
        }
    } else if let Some(suggestion) = data.live.suggestions.first() {
        let request = suggestion.request;
        let from = &data
            .nodes
            .iter()
            .find(|n| n.id == suggestion.item)
            .unwrap()
            .title;
        contents.push(Box::new(button(
            format!("Approve: {from} to {}", suggestion.title),
            move |s: &mut State, _| {
                s.changes.push(Change::Decide {
                    request,
                    accept: true,
                });
            },
        )));
    }
    Box::new(el("main", contents).attr(
        "style",
        "background:#eff4f2;color:#17372f;box-sizing:border-box;min-height:100vh",
    ))
}

fn text(dom: &ScriptedDom, node: NodeId) -> String {
    let mut s = dom.text(node).unwrap_or("").to_owned();
    for n in dom.dom_children(node) {
        s.push_str(&text(dom, n))
    }
    s
}

fn find(dom: &ScriptedDom, node: NodeId, tag: &str, title: &str) -> Option<NodeId> {
    if dom
        .element_name(node)
        .is_some_and(|n| n.local.to_string() == tag)
        && text(dom, node).starts_with(title)
    {
        return Some(node);
    }
    dom.dom_children(node)
        .find_map(|n| find(dom, n, tag, title))
}

struct Step {
    data: Data,
    actions: &'static [&'static str],
    done: mpsc::Sender<Vec<Change>>,
}
static UI: OnceLock<mpsc::Sender<Step>> = OnceLock::new();

pub(super) fn drive(data: &Data, actions: &'static [&'static str]) -> Vec<Change> {
    let (tx, rx) = mpsc::channel();
    UI.get()
        .unwrap()
        .send(Step {
            data: data.clone(),
            actions,
            done: tx,
        })
        .unwrap();
    rx.recv_timeout(std::time::Duration::from_secs(50)).unwrap()
}

pub(super) fn run(network: fn()) {
    let (tx, rx) = mpsc::channel();
    UI.set(tx).unwrap();
    let worker = std::thread::spawn(network);
    let complete = Rc::new(std::cell::Cell::new(false));
    let finished = complete.clone();
    let slot = Rc::new(RefCell::new(None::<cambium_genet_winit_host::CaptureFrame>));
    let frame = slot.clone();
    let mut writing = None;
    let (done, ready) = mpsc::channel::<(mpsc::Sender<Vec<Change>>, Vec<Change>)>();
    let mut hooks: Hooks = inert_hooks();
    hooks.frame = Box::new(move |ctx| {
        if frame.borrow().is_some() {
            return true;
        }
        let Ok(step) = rx.try_recv() else { return true };
        ctx.runner.update(|s| {
            let mut data = step.data;
            data.nodes.sort_by_key(|n| match n.title.as_str() {
                "First" | "Reviewed" => 0,
                "Second" => 1,
                "Third" => 2,
                "Fourth" => 3,
                "Fifth" => 4,
                "Last" => 5,
                _ => 6,
            });
            s.data = Some(data);
            s.changes.clear();
            s.follow();
        });
        let mut capture = false;
        for label in step.actions {
            if *label == "capture" {
                capture = true;
                continue;
            }
            let pointer = label.strip_prefix("move:");
            let node = {
                let dom = ctx.runner.dom();
                let dom = dom.borrow();
                let root = ctx.runner.root();
                if let Some(wanted) = label.strip_prefix("see:") {
                    assert!(
                        text(&dom, root).contains(wanted),
                        "missing {wanted} in {}",
                        text(&dom, root)
                    );
                    continue;
                }
                if let Some(wanted) = label.strip_prefix("absent:") {
                    assert!(!text(&dom, root).contains(wanted), "unexpected {wanted}");
                    continue;
                }
                let tag = if pointer.is_some() { "div" } else { "button" };
                find(&dom, root, tag, pointer.unwrap_or(label))
                    .unwrap_or_else(|| panic!("missing {label} in {}", text(&dom, root)))
            };
            if pointer.is_some() {
                let event = |phase| PointerEvent::new(phase, (65., 75.), (100., 100.));
                ctx.runner
                    .dispatch_pointer_down(node, event(PointerPhase::Down));
                ctx.runner.dispatch_pointer_move(event(PointerPhase::Move));
                ctx.runner.dispatch_pointer_up(event(PointerPhase::Up));
            } else {
                ctx.runner.dispatch_click(node, PointerClick::at((1., 1.)));
            }
        }
        let changes = ctx
            .runner
            .update_deferred(|s| std::mem::take(&mut s.changes));
        if capture {
            let frame = frame.clone();
            *ctx.capture = Some(Box::new(move |result| {
                *frame.borrow_mut() = Some(result.expect("presented Co-op frame"));
            }));
            done.send((step.done, changes)).unwrap();
        } else {
            step.done.send(changes).unwrap();
        }
        true
    });
    let closed = Rc::new(std::cell::Cell::new(false));
    let ended = closed.clone();
    let handle = Rc::new(RefCell::new(Some(worker)));
    let running = handle.clone();
    hooks.after_frame = Box::new(move |ctx| {
        if writing.is_none() {
            writing = ready.try_recv().ok();
        }
        let next = slot
            .borrow_mut()
            .as_mut()
            .and_then(|capture| capture.poll());
        if let Some(next) = next {
            let (_, frame) = next.expect("native GPU readback");
            assert!(
                frame.width > 100 && frame.rgba.chunks_exact(4).any(|px| px != &frame.rgba[..4])
            );
            if let Some(path) = std::env::var_os("COOP_FLEET_CAPTURE") {
                let out = std::fs::File::create_new(path).unwrap();
                let mut png = png::Encoder::new(out, frame.width, frame.height);
                png.set_color(png::ColorType::Rgba);
                png.set_depth(png::BitDepth::Eight);
                png.write_header()
                    .unwrap()
                    .write_image_data(&frame.rgba)
                    .unwrap();
            }
            slot.borrow_mut().take();
            let (answer, changes) = writing.take().unwrap();
            answer.send(changes).unwrap();
            finished.set(true);
        }
        if running.borrow().as_ref().unwrap().is_finished() {
            *ctx.close = true;
            ended.set(true);
        }
    });
    let window = HostOptions {
        title: "Mere · Co-op".into(),
        initial_logical_size: (548., 628.),
        ..Default::default()
    };
    cambium_genet_winit_host::run(window,move |_,_,_| Init {
        state: State::default(), logic:view as Logic,
        sheet:format!("{} body {{margin:0;background:#eff4f2; color:#17372f}} main {{display:flex;flex-direction:column;gap:12px;padding:24px}} button {{background:white;color:#17372f;padding:8px;border-radius:6px;min-height:40px}} button[aria-pressed=true] {{background:#aee7da}} h1 {{font-size:22px;color:#17372f}}",cambium::SHELL_CSS),
        fonts:vec![], images:vec![],
    },hooks).unwrap();
    assert!(closed.get(), "viewer closed early");
    handle.borrow_mut().take().unwrap().join().unwrap();
    assert!(complete.get(), "no presented image");
}
