use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::view::ProjectionLayoutView;
use cartography::canvas::dynamics_spec::DynamicsSpec;
use cartography::canvas::{
    BoardBackdrop, BoardCard, BoardFit, BoardFootprint, BoardRect, BoardRelation, BoardScene,
    BoardTransform, CardMotion, PhysicsTransport, Speed,
};
use graphshell_client::frozen::Satisfaction;
use graphshell_client::{AcceptedLabelUpdate, MountedScene};
use sceno::{InstanceId, StandIn};

mod interaction;
use interaction::Navigation;
pub use interaction::{BoardEvent, BoardInput};

#[cfg(test)]
mod tests;

static NEXT_SEMANTIC_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Folding {
    drawn_as: HashMap<u32, String>,
    hides: HashMap<u32, usize>,
    summaries: Vec<(u32, Vec<InstanceId>, Option<String>)>,
}

fn folding(mounted: &MountedScene) -> Folding {
    let mut folding = Folding::default();
    for (fold_id, fold) in mounted.scene.tables.active_folds() {
        match &fold.stand_in {
            StandIn::Member(stand_in) => {
                for member in fold.members.iter().filter(|m| *m != stand_in) {
                    folding.drawn_as.insert(member.0, stand_in.0.to_string());
                }
                *folding.hides.entry(stand_in.0).or_default() += fold.members.len() - 1;
            },
            StandIn::Summary { label } => {
                let id = format!("fold:{}", fold_id.0);
                for member in &fold.members {
                    folding.drawn_as.insert(member.0, id.clone());
                }
                folding.summaries.push((
                    fold_id.0,
                    fold.members.clone(),
                    label.clone().or_else(|| fold.label.clone()),
                ));
            },
        }
    }
    folding
}

pub fn board_scene(mounted: &MountedScene) -> BoardScene {
    let tables = &mounted.scene.tables;
    let bounds = tables.bounds;
    let layout = ProjectionLayoutView::from_scene(&mounted.scene);
    let folding = folding(mounted);
    let mut view =
        scenery::SceneView::new(scenery::ViewId::mint(), bounds.size, Default::default());
    view.present(&scenery::ViewInput::new(
        mounted.scene.epoch,
        mounted.scene.revision,
        tables,
    ));
    let mut cards: Vec<BoardCard> = view
        .items()
        .filter_map(|geometry| {
            let instance = geometry.instance;
            let item = mounted.scene.active_item(instance)?;
            let footprint = match &item.footprint {
                sceno::Footprint::Rect { .. } => BoardFootprint::Rect {
                    width: geometry.bounds.size.w,
                    height: geometry.bounds.size.h,
                },
                other => BoardFootprint::from(other),
            };
            Some(BoardCard {
                id: instance.0.to_string(),
                title: mounted
                    .presentation
                    .offers_for(instance)
                    .and_then(|offers| offers.first())
                    .map(|offer| offer.semantics.label.clone())
                    .unwrap_or_default(),
                slot: (geometry.ground.x, geometry.ground.y),
                site: tables
                    .sources
                    .get(item.source.0 as usize)
                    .and_then(|source| source.as_ref())
                    .map(|source| source.adapter.clone())
                    .unwrap_or_default(),
                footprint,
                pinned: Satisfaction::is_pinned(tables, instance),
                lead: instance.0 == 0,
                folded: folding.hides.get(&instance.0).copied().unwrap_or(0),
            })
        })
        .collect();
    for (index, members, label) in &folding.summaries {
        let Some(first) = members.iter().find_map(|m| mounted.scene.active_item(*m)) else {
            continue;
        };
        let Some(summary) = view.folds().iter().find(|f| f.fold.0 == *index) else {
            continue;
        };
        cards.push(BoardCard {
            id: format!("fold:{index}"),
            title: label.clone().unwrap_or_default(),
            slot: (summary.ground.x, summary.ground.y),
            site: String::new(),
            footprint: BoardFootprint::from(&first.footprint),
            pinned: false,
            lead: false,
            folded: members.len(),
        });
    }
    let end = |instance: InstanceId| {
        folding
            .drawn_as
            .get(&instance.0)
            .cloned()
            .unwrap_or_else(|| instance.0.to_string())
    };
    let drawn: BTreeSet<String> = cards.iter().map(|card| card.id.clone()).collect();
    let mut seen = BTreeSet::new();
    let relations = tables
        .relations
        .iter()
        .flatten()
        .filter_map(|relation| {
            let (from, to) = (end(relation.from), end(relation.to));
            let kind = relation.kind.clone();
            let shown = from != to && drawn.contains(&from) && drawn.contains(&to);
            (shown && seen.insert((from.clone(), to.clone(), kind.clone())))
                .then_some(BoardRelation { from, to, kind })
        })
        .collect();
    BoardScene {
        bounds: BoardRect::new(
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.w,
            bounds.size.h,
        ),
        backdrops: layout
            .backdrops
            .iter()
            .map(|backdrop| BoardBackdrop {
                rect: BoardRect::new(backdrop.x, backdrop.y, backdrop.width, backdrop.height),
                kind: backdrop.kind.clone(),
                collidable: backdrop.collidable,
            })
            .collect(),
        cards,
        relations,
    }
}

type StartTransport = Box<dyn FnOnce() -> Option<Box<dyn PhysicsTransport>>>;

#[derive(Default)]
pub struct RemoteBoard {
    board: CardMotion,
    navigation: Navigation,
    scene: BoardScene,
    drawn_cards: HashMap<InstanceId, usize>,
    frame: BoardRect,
    semantic_generation: u64,
    rectangular_cards: bool,
    moving: bool,
    position: Option<(scenotime::SceneEpoch, Option<u64>, Option<String>)>,
    speed: Speed,
    start: Option<StartTransport>,
}

impl RemoteBoard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_transport(transport: Box<dyn PhysicsTransport>) -> Self {
        Self {
            board: CardMotion::with_transport(transport),
            ..Self::default()
        }
    }

    pub fn when_needed(
        start: impl FnOnce() -> Option<Box<dyn PhysicsTransport>> + 'static,
    ) -> Self {
        Self {
            start: Some(Box::new(start)),
            ..Self::default()
        }
    }

    #[cfg(feature = "board-gpu")]
    pub fn set_physics_device(&mut self, device: Option<cartography::canvas::PhysicsDevice>) {
        self.invalidate_semantic_geometry();
        self.board.set_physics_device(device);
    }

    pub fn sync(
        &mut self,
        mounted: Option<&MountedScene>,
        revision: Option<u64>,
        stage: Option<&DynamicsSpec>,
        speed: Speed,
    ) {
        self.sync_scoped(mounted, revision, None, stage, speed)
    }

    pub fn sync_reading(
        &mut self,
        mounted: Option<&MountedScene>,
        revision: Option<u64>,
        identity: Option<&str>,
    ) {
        let position =
            mounted.map(|mounted| (mounted.scene.epoch, revision, identity.map(str::to_owned)));
        let changed = position != self.position;
        self.sync_scoped(mounted, revision, identity, None, Speed::REAL_TIME);
        if changed {
            self.board.restore();
        }
        self.board.halt();
    }

    pub fn sync_scoped(
        &mut self,
        mounted: Option<&MountedScene>,
        revision: Option<u64>,
        identity: Option<&str>,
        stage: Option<&DynamicsSpec>,
        speed: Speed,
    ) {
        if mounted.is_some()
            && let Some(start) = self.start.take()
            && let Some(transport) = start()
        {
            self.invalidate_semantic_geometry();
            self.board = CardMotion::with_transport(transport);
            self.board.set_speed(self.speed);
        }
        if let Some(stage) = stage {
            let _ = self.board.set_stage(stage);
        }
        if speed != self.speed {
            self.speed = speed;
            self.board.set_speed(speed);
        }
        let Some(mounted) = mounted else {
            self.invalidate_semantic_geometry();
            self.scene = BoardScene::default();
            self.rectangular_cards = false;
            self.drawn_cards.clear();
            self.frame = BoardRect::default();
            self.board.sync(Vec::new());
            self.navigation = Navigation::default();
            self.position = None;
            return;
        };
        if let Some((epoch, previous_revision, previous_identity)) = self.position.as_ref()
            && *epoch == mounted.scene.epoch
            && *previous_revision == revision
            && previous_identity.as_deref() == identity
            && !self.board.is_empty()
        {
            return;
        }
        self.invalidate_semantic_geometry();
        self.scene = board_scene(mounted);
        self.rectangular_cards = self.scene.cards.iter().all(|card| {
            matches!(card.footprint, BoardFootprint::Rect { width, height }
                if width.is_finite() && height.is_finite() && width >= 0.0 && height >= 0.0)
        });
        self.drawn_cards.clear();
        self.drawn_cards.extend(
            self.scene
                .cards
                .iter()
                .enumerate()
                .filter_map(|(index, card)| card.id.parse().ok().map(|id| (InstanceId(id), index))),
        );
        self.frame = self.scene.frame();
        let new_owner = self.position.as_ref().is_none_or(|(epoch, _, owner)| {
            *epoch != mounted.scene.epoch || owner.as_deref() != identity
        }) || self.board.is_empty();
        self.navigation
            .reconcile(mounted, new_owner, &mut self.board);
        self.board
            .mount(mounted.scene.epoch, &mounted.scene.tables, new_owner);
        if let Some(id) = self.navigation.focus.clone() {
            self.set_focus(Some(&id));
        }
        self.position = Some((mounted.scene.epoch, revision, identity.map(str::to_owned)));
    }

    pub fn apply_label_changes(
        &mut self,
        mounted: &MountedScene,
        identity: Option<&str>,
        update: &AcceptedLabelUpdate,
    ) -> bool {
        let (Some((epoch, revision, attached)), Some(identity)) =
            (self.position.as_mut(), identity)
        else {
            return false;
        };
        if *epoch != update.epoch
            || mounted.scene.epoch != update.epoch
            || *revision != Some(update.base.0)
            || mounted.scene.revision != update.revision
            || update.base.0 >= update.revision.0
            || attached.as_deref() != Some(identity)
            || self.board.is_empty()
        {
            return false;
        }

        for change in &update.changes {
            if let Some(&index) = self.drawn_cards.get(&change.instance) {
                let title = &mut self.scene.cards[index].title;
                title.clear();
                title.push_str(change.board_label());
            }
        }
        *revision = Some(update.revision.0);
        self.invalidate_semantic_geometry();
        true
    }

    pub fn title_change_visible(
        &self,
        update: &AcceptedLabelUpdate,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> bool {
        if !matches!(&self.position, Some((epoch, Some(revision), _))
            if *epoch == update.epoch && *revision == update.base.0)
        {
            return false;
        }
        let frame = if fit.frame_edges {
            self.frame
        } else {
            self.scene.bounds
        };
        let transform = fit.transform(frame, width as f32, height as f32);
        update.changes.iter().any(|change| {
            let Some(card) = self.drawn_card(change.instance) else {
                return false;
            };
            card.title != change.board_label()
                && (fit.card_scale.is_some()
                    || self.scene.title_intersects_viewport(
                        &self.board,
                        card,
                        (width, height),
                        fit,
                        transform,
                    ))
        })
    }

    pub fn set_step_budget(&mut self, budget: Option<cartography::canvas::StepBudget>) {
        self.board.set_step_budget(budget);
    }

    pub fn speed(&self) -> Speed {
        self.speed
    }

    pub fn tick(&mut self) -> bool {
        let settling = self.board.is_settling();
        let moving = self.board.tick();
        if settling || moving || self.moving {
            self.invalidate_semantic_geometry();
        }
        self.moving = moving;
        moving
    }

    pub fn board(&self) -> &CardMotion {
        &self.board
    }

    pub fn board_mut(&mut self) -> &mut CardMotion {
        self.invalidate_semantic_geometry();
        &mut self.board
    }

    fn invalidate_semantic_geometry(&mut self) {
        if self.semantic_generation != u64::MAX {
            self.semantic_generation = NEXT_SEMANTIC_GENERATION
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |revision| {
                    revision.checked_add(1)
                })
                .unwrap_or(u64::MAX);
        }
    }

    pub fn semantic_geometry(
        &self,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> Option<(u64, BoardTransform)> {
        if !self.rectangular_cards
            || !self.board.has_synchronous_positions()
            || self.position.is_none()
            || self.semantic_generation == u64::MAX
            || self.moving
            || self.board.is_settling()
            || fit.card_scale.is_some()
        {
            return None;
        }
        let frame = if fit.frame_edges {
            self.frame
        } else {
            self.scene.bounds
        };
        let transform = fit.transform(frame, width as f32, height as f32);
        (transform.scale.is_finite()
            && transform.scale > 0.0
            && transform.origin.0.is_finite()
            && transform.origin.1.is_finite())
        .then_some((self.semantic_generation, transform))
    }

    pub fn scene(&self) -> &BoardScene {
        &self.scene
    }

    pub fn drawn_card(&self, instance: InstanceId) -> Option<&BoardCard> {
        let &index = self.drawn_cards.get(&instance)?;
        Some(&self.scene.cards[index])
    }

    pub fn set_focus(&mut self, instance: Option<&str>) {
        self.navigation.focus = instance.map(str::to_owned);
        for card in &mut self.scene.cards {
            card.lead = instance == Some(card.id.as_str());
        }
    }

    pub fn overlaps(&self) -> usize {
        self.scene.overlaps(&self.board)
    }

    pub fn energy(&self) -> f32 {
        self.board.energy()
    }

    pub fn gap(&self, a: &str, b: &str) -> Option<f32> {
        self.board.gap(a, b)
    }

    pub fn is_settling(&self) -> bool {
        self.board.is_settling()
    }
}
