use std::collections::{HashMap, HashSet};

use kernel::graph::NodeKey;

#[derive(Default)]
pub(crate) struct SlotAssigner {
    owner: Vec<Option<NodeKey>>,
    last_owner: Vec<Option<NodeKey>>,
    slot_of: HashMap<NodeKey, usize>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Reassigned {
    pub released: Vec<usize>,
    pub taken: Vec<(usize, NodeKey)>,
}

impl SlotAssigner {
    pub fn grow(&mut self, cap: usize) {
        let cap = cap.max(self.owner.len());
        self.owner.resize(cap, None);
        self.last_owner.resize(cap, None);
    }

    pub fn release(&mut self, gone: impl Fn(NodeKey) -> bool) {
        for owner in &mut self.owner {
            if let Some(key) = *owner
                && gone(key)
            {
                self.slot_of.remove(&key);
                *owner = None;
            }
        }
    }

    pub fn capacity(&self) -> usize {
        self.owner.len()
    }

    pub fn slot(&self, key: NodeKey) -> Option<usize> {
        self.slot_of.get(&key).copied()
    }

    #[cfg(test)]
    pub fn holds(&self, key: NodeKey) -> bool {
        self.slot_of.contains_key(&key)
    }

    pub fn len(&self) -> usize {
        self.slot_of.len()
    }

    pub fn assign(&mut self, chosen: &[NodeKey]) -> Reassigned {
        let keep: HashSet<NodeKey> = chosen.iter().copied().take(self.owner.len()).collect();
        let mut out = Reassigned::default();
        for (slot, owner) in self.owner.iter_mut().enumerate() {
            if let Some(key) = *owner
                && !keep.contains(&key)
            {
                self.slot_of.remove(&key);
                *owner = None;
                out.released.push(slot);
            }
        }
        let mut free: Vec<usize> = (0..self.owner.len())
            .filter(|&slot| self.owner[slot].is_none())
            .collect();
        free.sort_by_key(|&slot| self.last_owner[slot].is_some());
        let left: HashMap<NodeKey, usize> = free
            .iter()
            .filter_map(|&slot| Some((self.last_owner[slot]?, slot)))
            .collect();
        let mut waiting = Vec::new();
        for &key in chosen.iter().take(self.owner.len()) {
            if self.slot_of.contains_key(&key) {
                continue;
            }
            match left.get(&key) {
                Some(&slot) => self.seat(slot, key, &mut out),
                None => waiting.push(key),
            }
        }
        free.retain(|&slot| self.owner[slot].is_none());
        for (key, slot) in waiting.into_iter().zip(free) {
            self.seat(slot, key, &mut out);
        }
        out
    }

    fn seat(&mut self, slot: usize, key: NodeKey, out: &mut Reassigned) {
        self.owner[slot] = Some(key);
        self.last_owner[slot] = Some(key);
        self.slot_of.insert(key, slot);
        out.taken.push((slot, key));
    }

    pub fn holders(&self) -> impl Iterator<Item = (NodeKey, usize)> + '_ {
        self.slot_of.iter().map(|(&key, &slot)| (key, slot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::geometry::PortablePoint;
    use kernel::graph::{Graph, apply};

    fn keys(n: usize) -> Vec<NodeKey> {
        let mut graph = Graph::new();
        (0..n)
            .map(|i| {
                apply::add_node(
                    &mut graph,
                    None,
                    format!("mere://n/{i}"),
                    PortablePoint::new(0.0, 0.0),
                )
            })
            .collect()
    }

    #[test]
    fn assignment_is_stable_across_frames() {
        let k = keys(6);
        let mut pool = SlotAssigner::default();
        pool.grow(3);
        let first = pool.assign(&[k[0], k[1], k[2]]);
        assert_eq!(first.taken.len(), 3);
        let slots: Vec<_> = k[..3].iter().map(|&key| pool.slot(key).unwrap()).collect();
        let same = pool.assign(&[k[2], k[0], k[1]]);
        assert_eq!(same, Reassigned::default());
        let swap = pool.assign(&[k[0], k[3], k[2]]);
        assert_eq!(swap.released, vec![slots[1]]);
        assert_eq!(swap.taken, vec![(slots[1], k[3])]);
        assert_eq!(pool.slot(k[0]), Some(slots[0]));
        assert_eq!(pool.slot(k[2]), Some(slots[2]));
        assert!(!pool.holds(k[1]));
        pool.assign(&k);
        assert_eq!(pool.len(), 3);
    }

    #[test]
    fn growing_keeps_every_holder_and_a_released_seat_is_free_again() {
        let k = keys(5);
        let mut pool = SlotAssigner::default();
        pool.grow(2);
        pool.assign(&k[..2]);
        let held: Vec<_> = k[..2].iter().map(|&key| pool.slot(key)).collect();
        pool.grow(4);
        pool.grow(1);
        assert_eq!(pool.capacity(), 4);
        assert_eq!(pool.assign(&k[..2]), Reassigned::default());
        assert_eq!(
            held,
            k[..2].iter().map(|&key| pool.slot(key)).collect::<Vec<_>>()
        );
        pool.release(|key| key == k[0]);
        assert!(!pool.holds(k[0]) && pool.holds(k[1]));
        pool.assign(&k[1..]);
        assert_eq!(pool.len(), 4);
    }
}
