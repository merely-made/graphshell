use super::{BoardFit, CardMotion, MountedScene, RemoteBoard};
use scenery::{FrameStamp, Gestures, Input, NoSlots, SelectMode, Target, ViewRequest};
use scenotime::SceneTables;
use std::collections::BTreeSet;

pub type BoardInput = Input;

#[derive(Clone, Debug, PartialEq)]
pub enum BoardEvent {
    Selected(Option<String>),
    Focused(String),
    Activate(String),
    Context(Option<String>, sceno::Vec2),
    MoveStarted(String),
    Moved(String, sceno::Vec2),
    MoveEnded(String),
    Cancelled,
    Camera(scenery::Camera),
}

pub(super) struct Navigation {
    gestures: Gestures,
    pub(super) focus: Option<String>,
    selected: BTreeSet<String>,
    previous: Option<SceneTables>,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            gestures: Gestures::new(Default::default()),
            focus: None,
            selected: BTreeSet::new(),
            previous: None,
        }
    }
}

impl Navigation {
    pub(super) fn reconcile(
        &mut self,
        mounted: &MountedScene,
        new_binding: bool,
        board: &mut CardMotion,
    ) {
        let after = &mounted.scene.tables;
        let carry = |name: &str| -> Option<String> {
            if let Some(index) = name.strip_prefix("fold:") {
                let index: u32 = index.parse().ok()?;
                return (!new_binding && after.active_folds().iter().any(|(id, _)| id.0 == index))
                    .then(|| name.to_owned());
            }
            let id = sceno::InstanceId(name.parse().ok()?);
            if new_binding {
                scenery::carry::same_source(self.previous.as_ref()?, id, after)
                    .map(|id| id.0.to_string())
            } else {
                mounted.scene.active_item(id).map(|_| name.to_owned())
            }
        };
        self.focus = self.focus.as_deref().and_then(carry);
        self.selected = self.selected.iter().filter_map(|id| carry(id)).collect();
        if new_binding {
            self.gestures.cancel();
            self.gestures.set_focus(None);
            board.cancel_drag();
        }
        self.previous = Some(after.clone());
    }
}

impl RemoteBoard {
    pub fn set_gesture_settings(&mut self, settings: scenery::GestureSettings) {
        self.navigation.gestures.set_settings(settings);
    }

    /// Release a capture when this surface loses input, even without a new frame.
    pub fn cancel_input(&mut self) {
        self.navigation.gestures.cancel();
        self.board_mut().cancel_drag();
    }

    pub fn selected_cards(&self) -> &BTreeSet<String> {
        &self.navigation.selected
    }

    pub fn focused_card(&self) -> Option<&str> {
        self.navigation.focus.as_deref()
    }

    pub fn present(&self, width: u32, height: u32, fit: BoardFit) -> FrameStamp {
        self.scene.present(&self.board, width, height, fit).stamp()
    }

    /// The same rectangles used for the painted cards. Fold table slots and item
    /// slots occupy different namespaces, even when a sparse table has holes.
    pub fn semantic_cards(
        &self,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> Vec<(u64, String, [f32; 4])> {
        let frame = self.scene.present(&self.board, width, height, fit);
        frame
            .view()
            .semantics()
            .into_iter()
            .filter_map(|semantic| {
                let id = semantic.target.item()?.id;
                let card = &self.scene.cards[frame.row(id)?];
                let target = if let Some(fold) = card.id.strip_prefix("fold:") {
                    Target::Fold(
                        frame
                            .view()
                            .reference(scenotime::FoldId(fold.parse().ok()?)),
                    )
                } else {
                    Target::Item(
                        frame
                            .view()
                            .reference(sceno::InstanceId(card.id.parse().ok()?)),
                    )
                };
                let r = semantic.bounds;
                Some((
                    target.access_key()?,
                    card.labelled(),
                    [r.origin.x, r.origin.y, r.size.w, r.size.h],
                ))
            })
            .collect()
    }

    /// Judge a press against the presented frame. Navigation and captures use
    /// occurrence handles, never a display row or a source string.
    pub fn input(
        &mut self,
        stamp: FrameStamp,
        size: (u32, u32),
        fit: BoardFit,
        input: &BoardInput,
    ) -> Result<Vec<BoardEvent>, scenery::StaleFrame> {
        let mut events = Vec::new();
        let (handled, names) = {
            let frame = self
                .scene
                .displayed(&self.board, size.0, size.1, fit)
                .map_err(|current| scenery::StaleFrame {
                    given: stamp,
                    current,
                })?;
            let view = frame.view();
            if stamp != frame.stamp() {
                return Err(scenery::StaleFrame {
                    given: stamp,
                    current: frame.stamp(),
                });
            }
            let focus = self
                .navigation
                .focus
                .as_deref()
                .and_then(|name| frame.instance(name));
            self.navigation
                .gestures
                .set_focus(focus.map(|id| Target::Item(view.item_ref(id))));
            let handled = self
                .navigation
                .gestures
                .handle(stamp, input, view, &NoSlots)?;
            let names = handled
                .requests
                .iter()
                .map(|request| {
                    let item = match *request {
                        ViewRequest::Select { target, .. }
                        | ViewRequest::Activate(target)
                        | ViewRequest::Focus(target)
                        | ViewRequest::Context { target, .. } => target.item(),
                        ViewRequest::BeginMove(item)
                        | ViewRequest::Move { item, .. }
                        | ViewRequest::EndMove(item)
                        | ViewRequest::CancelMove(item) => Some(item),
                        _ => None,
                    }?;
                    Some(
                        self.scene
                            .cards
                            .get(frame.row(view.resolve(item)?)?)?
                            .id
                            .clone(),
                    )
                })
                .collect::<Vec<_>>();
            (handled, names)
        };
        for (request, name) in handled.requests.into_iter().zip(names) {
            match (request, name) {
                (ViewRequest::Select { mode, .. }, name) => {
                    if mode == SelectMode::Replace {
                        self.navigation.selected.clear();
                    }
                    if let Some(id) = &name {
                        if !self.navigation.selected.insert(id.clone()) {
                            self.navigation.selected.remove(id);
                        }
                    }
                    self.set_focus(name.as_deref());
                    events.push(BoardEvent::Selected(name));
                },
                (ViewRequest::Focus(_), Some(id)) => {
                    self.set_focus(Some(&id));
                    events.push(BoardEvent::Focused(id));
                },
                (ViewRequest::BeginMove(_), Some(id)) => {
                    if self.board_mut().drag_start(&id) {
                        events.push(BoardEvent::MoveStarted(id));
                    } else {
                        self.navigation.gestures.refuse_move();
                    }
                },
                (ViewRequest::Move { to, .. }, Some(id))
                    if self.board_mut().drag_move(to.x, to.y) =>
                {
                    events.push(BoardEvent::Moved(id, to));
                },
                (ViewRequest::EndMove(_), Some(id)) if self.board_mut().drag_end() => {
                    events.push(BoardEvent::MoveEnded(id));
                },
                (ViewRequest::CancelMove(_), _) => {
                    self.board_mut().cancel_drag();
                    events.push(BoardEvent::Cancelled);
                },
                (ViewRequest::Activate(_), Some(id)) => events.push(BoardEvent::Activate(id)),
                (ViewRequest::Context { at, .. }, id) => events.push(BoardEvent::Context(id, at)),
                (ViewRequest::Camera(camera), _) => events.push(BoardEvent::Camera(camera)),
                _ => {},
            }
        }
        Ok(events)
    }
}
