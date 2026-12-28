//! Pack the single-occurrence path for the existing Seiche row layout.
//! The row number is an external address, not an occurrence. Only the
//! graph adapter maps it back. Projected and focused paths use the list.
use super::{MapScene, Positions};
use crate::canvas::node_billboard::Solid;
use crate::canvas::node_looks::{LookTable, NodeLook};
use crate::canvas::node_places::Places;
use crate::canvas::node_tier::ShownPages;
use kernel::graph::NodeKey;
use scenery::PositionSource;

pub(in crate::canvas) struct UploadBody<'a> {
    pub look: &'a NodeLook,
    pub marks: u16,
    pub solid: Solid,
    pub linked: bool,
}

impl MapScene {
    pub(in crate::canvas) fn upload_body<'a>(
        &self,
        row: usize,
        looks: &'a LookTable,
        shown: &ShownPages,
    ) -> Option<UploadBody<'a>> {
        let key = NodeKey::new(row);
        let id = self.primary(key)?;
        if !self.snapshot.tables.items[id.0 as usize].as_ref()?.visible || !shown.page(key) {
            return None;
        }
        Some(UploadBody {
            look: looks.look(key)?,
            marks: looks.marks(key),
            solid: self.solid(id)?,
            linked: shown.links_of(key),
        })
    }

    pub(in crate::canvas) fn upload_positions<'a>(
        &'a self,
        places: &'a Places,
    ) -> impl Iterator<Item = u32> + 'a {
        let positions = Positions {
            focus: &self.spatial,
            slots: &self.slots,
            places,
        };
        (0..places.rows().len()).flat_map(move |row| {
            let point = self
                .primary(NodeKey::new(row))
                .and_then(|id| positions.position(id));
            let bits = |v: f32| if v.is_finite() { v.to_bits() } else { 0 };
            point.map_or([0; 4], |p| [bits(p.x), bits(p.y), 0, 0])
        })
    }
}
