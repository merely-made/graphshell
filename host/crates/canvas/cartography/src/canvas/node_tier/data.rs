use std::collections::HashSet;

use kernel::graph::NodeKey;
use scenograph::link::LinkKey;
use scenograph::suggestion::SuggestionMark;

use crate::canvas::edge_cells::HeldLink;

pub(crate) mod flags {
    pub const VISIBLE: u32 = 1;
    pub const BODY: u32 = 1 << 1;
    pub const LINKED: u32 = 1 << 2;
    pub const LOUD: u32 = 1 << 3;
    pub const HOLLOW: u32 = 1 << 4;
    pub const UNDERLINE: u32 = 1 << 5;
}

pub(crate) mod shape {
    pub const ROUNDED: u32 = 0;
    pub const DIAMOND: u32 = 1;
    pub const HEXAGON: u32 = 2;
}

pub(crate) mod link {
    pub const BEFORE: u32 = 1;
    pub const AFTER: u32 = 1 << 1;
    pub const SELECTED: u32 = 1 << 2;

    pub const FORWARD: u32 = 0;
    pub const REVERSE: u32 = 1;
    pub const OPPOSED: u32 = 2;
}

const RING_STEPS: f32 = 4.0;
const WIDTH_STEPS: f32 = 4096.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NodeRow {
    pub half: f32,
    pub lift: f32,
    pub rgb: [u8; 3],
    pub opacity: f32,
    pub shape: u32,
    pub radius_fraction: f32,
    pub ring: f32,
    pub flags: u32,
}

impl NodeRow {
    pub(crate) fn words(self) -> [u32; 4] {
        let unit = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        let ring = (self.ring * RING_STEPS).round().clamp(0.0, 15.0) as u32;
        [
            self.half.to_bits(),
            self.lift.to_bits(),
            u32::from(self.rgb[0])
                | u32::from(self.rgb[1]) << 8
                | u32::from(self.rgb[2]) << 16
                | unit(self.opacity) << 24,
            (self.shape & 0x3)
                | (self.flags & 0xff) << 2
                | ring << 10
                | unit(self.radius_fraction) << 16,
        ]
    }
}

pub(crate) fn pack_link(from: u32, to: u32, rgba: [u8; 4], width: f32, bits: u32) -> [u32; 4] {
    let width = (width * WIDTH_STEPS).round().clamp(0.0, 65535.0) as u32;
    [from, to, u32::from_le_bytes(rgba), width | bits << 16]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownPages {
    pub scope: Option<HashSet<NodeKey>>,
    pub folded: HashSet<NodeKey>,
    pub fold_members: HashSet<NodeKey>,
}

impl ShownPages {
    pub(crate) fn page(&self, key: NodeKey) -> bool {
        self.scope.as_ref().is_none_or(|scope| scope.contains(&key)) && !self.folded.contains(&key)
    }

    pub(crate) fn links_of(&self, key: NodeKey) -> bool {
        self.page(key) && !self.fold_members.contains(&key)
    }
}

const ROWS_BEFORE_ALL: usize = 512;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Changed {
    #[default]
    Nothing,
    Rows(Vec<u32>),
    All,
}

impl Changed {
    pub(crate) fn row(&mut self, row: u32) {
        match self {
            Self::Nothing => *self = Self::Rows(vec![row]),
            Self::Rows(rows) if rows.len() < ROWS_BEFORE_ALL => rows.push(row),
            Self::Rows(_) => *self = Self::All,
            Self::All => {},
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowsKey {
    pub builds: u64,
    pub mark: SuggestionMark,
    pub ink: [u8; 3],
    pub categories: Vec<[u8; 3]>,
    pub shown: ShownPages,
}

#[derive(Default)]
pub(crate) struct NodeCpuData {
    pub positions: Vec<u32>,
    pub attrs: Vec<u32>,
    pub order: Vec<u32>,
    pub links: Vec<u32>,
    pub arrows: Vec<u32>,
    pub positions_changed: bool,
    pub attrs_changed: Changed,
    pub order_changed: bool,
    pub links_changed: bool,
    pub rows_key: Option<RowsKey>,
    pub places: Option<u64>,
    pub yaw: f32,
    pub patched: Vec<u32>,
    pub edits_read: usize,
    pub held_links: Option<Option<u64>>,
    pub selected_links: HashSet<LinkKey>,
    pub painted_links: Vec<HeldLink>,
    sort_scratch: Vec<u64>,
}

impl NodeCpuData {
    #[cfg(feature = "gpu-nodes")]
    pub(crate) fn everything_changed(&mut self) {
        self.positions_changed = true;
        self.attrs_changed = Changed::All;
        self.order_changed = true;
        self.links_changed = true;
    }

    pub(crate) fn rows(&self) -> usize {
        self.attrs.len() / 4
    }

    pub(crate) fn resize_rows(&mut self, rows: usize) {
        if self.rows() != rows {
            self.attrs.resize(rows * 4, 0);
            self.attrs_changed = Changed::All;
        }
    }

    pub(crate) fn set_row(&mut self, row: u32, words: [u32; 4]) {
        let at = row as usize * 4;
        if let Some(held) = self.attrs.get_mut(at..at + 4)
            && *held != words
        {
            held.copy_from_slice(&words);
            self.attrs_changed.row(row);
        }
    }

    pub(crate) fn flags_of(&self, row: usize) -> u32 {
        self.attrs
            .get(row * 4 + 3)
            .map_or(0, |word| (word >> 2) & 0xff)
    }

    pub(crate) fn sort_bodies(&mut self, yaw: f32) {
        let (s, c) = yaw.sin_cos();
        self.sort_scratch.clear();
        for row in 0..self.rows() {
            if self.flags_of(row) & flags::VISIBLE == 0 {
                continue;
            }
            let x = f32::from_bits(self.positions[row * 4]);
            let y = f32::from_bits(self.positions[row * 4 + 1]);
            let depth = (x * s + y * c).round().clamp(-2.0e9, 2.0e9) as i64;
            let biased = (depth + (1 << 31)) as u64;
            self.sort_scratch.push(biased << 32 | row as u64);
        }
        self.sort_scratch.sort_unstable();
        self.order.clear();
        self.order.extend(
            self.sort_scratch
                .iter()
                .map(|word| (word & 0xffff_ffff) as u32),
        );
        self.order_changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_packs_shape_colour_opacity_ring_and_flags() {
        let words = NodeRow {
            half: 18.0,
            lift: 4.0,
            rgb: [10, 20, 30],
            opacity: 0.6,
            shape: shape::HEXAGON,
            radius_fraction: 0.5,
            ring: 2.0,
            flags: flags::BODY | flags::LOUD,
        }
        .words();
        assert_eq!(f32::from_bits(words[0]), 18.0);
        assert_eq!(f32::from_bits(words[1]), 4.0);
        assert_eq!(words[2], 10 | 20 << 8 | 30 << 16 | 153 << 24);
        assert_eq!(words[3] & 0x3, shape::HEXAGON);
        assert_eq!((words[3] >> 2) & 0xff, flags::BODY | flags::LOUD);
        assert_eq!((words[3] >> 10) & 0xf, 8);
        assert_eq!((words[3] >> 16) & 0xff, 128);
    }

    #[test]
    fn bodies_sort_back_to_front_and_leave_out_hidden_pages() {
        let mut data = NodeCpuData::default();
        for (y, shown) in [(30.0f32, true), (-5.0, true), (10.0, false), (10.0, true)] {
            data.positions.extend([0, y.to_bits(), 0, 0]);
            let flags = if shown { flags::VISIBLE | flags::BODY } else { 0 };
            data.attrs.extend(
                NodeRow {
                    flags,
                    ..NodeRow::default()
                }
                .words(),
            );
        }
        data.sort_bodies(0.0);
        assert_eq!(data.order, vec![1, 3, 0]);
    }

    #[test]
    fn a_link_names_both_ends_and_carries_its_width_and_bits() {
        let words = pack_link(4, 9, [1, 2, 3, 4], 1.5, link::AFTER | link::SELECTED);
        assert_eq!((words[0], words[1]), (4, 9));
        assert_eq!(words[2], 1 | 2 << 8 | 3 << 16 | 4 << 24);
        assert_eq!((words[3] & 0xffff) as f32 / WIDTH_STEPS, 1.5);
        assert_eq!(words[3] >> 16, link::AFTER | link::SELECTED);
    }

    #[test]
    fn setting_the_same_row_again_reports_nothing() {
        let mut data = NodeCpuData {
            attrs: vec![0; 8],
            ..NodeCpuData::default()
        };
        data.set_row(1, [0; 4]);
        assert_eq!(data.attrs_changed, Changed::Nothing);
        data.set_row(1, [1, 2, 3, 4]);
        data.set_row(1, [1, 2, 3, 4]);
        assert_eq!(data.attrs_changed, Changed::Rows(vec![1]));
        for row in 0..=ROWS_BEFORE_ALL as u32 {
            data.attrs_changed.row(row);
        }
        assert_eq!(data.attrs_changed, Changed::All);
    }
}
