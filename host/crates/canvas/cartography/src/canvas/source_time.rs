use kernel::graph::{Graph, SourceTime};
use netrender::Scene;

use crate::canvas::Canvas;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceTimeSelection<Cursor> {
    Live,
    Historical(Cursor),
}

pub struct SourceTimeCanvas<Cursor> {
    live: Canvas,
    historical: Option<(Cursor, Canvas)>,
}

impl<Cursor> SourceTimeCanvas<Cursor>
where
    Cursor: Clone + Eq,
{
    pub fn new(live: Canvas) -> Self {
        Self {
            live,
            historical: None,
        }
    }

    pub fn from_source<Source>(source: &Source) -> Option<Self>
    where
        Source: SourceTime<Cursor = Cursor, Snapshot = Graph>,
    {
        let current = source.source_extent().current;
        source
            .source_snapshot(&current)
            .map(Canvas::with_graph)
            .map(Self::new)
    }

    pub fn selection(&self) -> SourceTimeSelection<Cursor> {
        self.historical
            .as_ref()
            .map(|(cursor, _)| SourceTimeSelection::Historical(cursor.clone()))
            .unwrap_or(SourceTimeSelection::Live)
    }

    pub fn is_historical(&self) -> bool {
        self.historical.is_some()
    }

    pub fn canvas(&self) -> &Canvas {
        self.historical
            .as_ref()
            .map(|(_, canvas)| canvas)
            .unwrap_or(&self.live)
    }

    pub fn live_canvas(&self) -> &Canvas {
        &self.live
    }

    pub fn live_canvas_mut(&mut self) -> &mut Canvas {
        &mut self.live
    }

    pub fn select<Source>(&mut self, source: &Source, cursor: Cursor) -> bool
    where
        Source: SourceTime<Cursor = Cursor, Snapshot = Graph>,
    {
        if cursor == source.source_extent().current {
            self.return_to_live();
            return true;
        }
        let Some(snapshot) = source.source_snapshot(&cursor) else {
            return false;
        };
        self.historical = Some((cursor, self.snapshot_canvas(snapshot)));
        true
    }

    pub fn return_to_live(&mut self) {
        self.historical = None;
    }

    pub fn refresh_live<Source>(&mut self, source: &Source) -> bool
    where
        Source: SourceTime<Cursor = Cursor, Snapshot = Graph>,
    {
        let current = source.source_extent().current;
        let Some(snapshot) = source.source_snapshot(&current) else {
            return false;
        };
        self.live = self.snapshot_canvas(snapshot);
        if self
            .historical
            .as_ref()
            .is_some_and(|(cursor, _)| *cursor == current)
        {
            self.return_to_live();
        }
        true
    }

    pub fn frame(&mut self, width: u32, height: u32) -> (Scene, bool) {
        match self.historical.as_mut() {
            Some((_, canvas)) => canvas.frame(width, height),
            None => self.live.frame(width, height),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.live.resize(width, height);
        if let Some((_, historical)) = self.historical.as_mut() {
            historical.resize(width, height);
        }
    }

    fn snapshot_canvas(&self, graph: Graph) -> Canvas {
        let geometry = self.live.cartography_geometry();
        let viewport = self.live.viewport();
        let selected = self.live.selected_members();
        let scope = self.live.scope_members();
        let strategy = self.live.layout_strategy().map(str::to_owned);
        let score = self.live.projection_score().cloned();
        let mut roles = self.live.arrangement_roles().clone();
        let role_members: Vec<_> = roles
            .items
            .drain()
            .filter_map(|(key, role)| Some((self.live.graph().get_node(key)?.id, role)))
            .collect();
        let anchor_stiffness = self.live.anchor_stiffness();

        let mut snapshot = Canvas::with_graph(graph);
        snapshot.set_viewport(viewport);
        snapshot.seed_cartography(geometry.iter());
        snapshot.apply_cartography_importance_metric(geometry.importance_metric());
        snapshot.apply_cartography_sizing(
            geometry.size_iter(),
            geometry.size_by_degree(),
            geometry.size_by_importance(),
        );
        snapshot.apply_cartography_sprites(geometry.sprite_iter());
        snapshot.apply_cartography_sprite_hulls(geometry.sprite_hull_iter());
        snapshot.apply_cartography_materials(geometry.material_iter());
        snapshot.apply_cartography_faces(geometry.face_iter());
        snapshot.set_selected_members(&selected);
        if let Some(scope) = scope {
            snapshot.scope_to_members(scope);
        }

        if let Some(strategy) = strategy {
            let positions = geometry
                .iter()
                .filter_map(|(id, (x, y))| {
                    snapshot
                        .graph()
                        .get_node_key_by_id(id)
                        .map(|key| (key, kernel::geometry::PortablePoint::new(x, y)))
                })
                .collect::<Vec<_>>();
            snapshot.set_layout_strategy(Some(strategy));
            snapshot.apply_strategy_positions(&positions);
            snapshot.set_projection_score(score);
            snapshot.set_anchor_stiffness(anchor_stiffness);
            snapshot.set_arrangement_roles(roles);
            for (member, role) in role_members {
                snapshot.set_member_role(member, Some(role));
            }
        }
        snapshot
    }
}
