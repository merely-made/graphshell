use std::collections::{BTreeMap, BTreeSet};

use super::trail::{NodeTrail, TrailVisit, kind};

type VisitKey = (u64, String, Option<u8>, usize);

struct Side<'a> {
    trail: &'a NodeTrail,
    keys: Vec<VisitKey>,
    at: BTreeMap<VisitKey, usize>,
}

impl<'a> Side<'a> {
    fn of(trail: &'a NodeTrail) -> Self {
        let mut seen: BTreeMap<(u64, &str, Option<u8>), usize> = BTreeMap::new();
        let keys: Vec<VisitKey> = trail
            .visits
            .iter()
            .map(|visit| {
                let count = seen
                    .entry((visit.at_ms, &visit.url, kind(visit.transition)))
                    .or_default();
                *count += 1;
                (
                    visit.at_ms,
                    visit.url.clone(),
                    kind(visit.transition),
                    *count,
                )
            })
            .collect();
        let at = keys.iter().cloned().zip(0..).collect();
        Self { trail, keys, at }
    }

    fn visit(&self, key: &VisitKey) -> Option<&'a TrailVisit> {
        self.at.get(key).map(|at| &self.trail.visits[*at])
    }

    fn surviving_from(&self, start: Option<u32>, kept: &BTreeSet<VisitKey>) -> Option<VisitKey> {
        let mut cursor = start;
        while let Some(at) = cursor {
            let key = &self.keys[at as usize];
            if kept.contains(key) {
                return Some(key.clone());
            }
            cursor = self.trail.visits[at as usize].parent;
        }
        None
    }

    fn forward(&self, key: &VisitKey) -> Option<(u64, Option<VisitKey>)> {
        self.visit(key).map(|visit| {
            let next = visit.forward.map(|next| self.keys[next as usize].clone());
            (visit.seen_ms, next)
        })
    }

    fn current(&self) -> Option<&VisitKey> {
        self.trail.current.map(|at| &self.keys[at as usize])
    }
}

pub fn merge_trails(shared: &NodeTrail, ours: &NodeTrail, theirs: &NodeTrail) -> NodeTrail {
    if ours == theirs || theirs == shared {
        return ours.clone();
    }
    if ours == shared {
        return theirs.clone();
    }
    let (base, a, b) = (Side::of(shared), Side::of(ours), Side::of(theirs));
    let kept: BTreeSet<VisitKey> = a
        .keys
        .iter()
        .chain(&b.keys)
        .filter(|key| {
            (a.at.contains_key(*key) && b.at.contains_key(*key)) || !base.at.contains_key(*key)
        })
        .cloned()
        .collect();
    let order: Vec<&VisitKey> = kept.iter().collect();
    let index: BTreeMap<&VisitKey, u32> = order.iter().copied().zip(0..).collect();

    let mut visits: Vec<TrailVisit> = Vec::with_capacity(order.len());
    let mut root: Option<u32> = None;
    for (at, key) in order.iter().enumerate() {
        let side = if a.at.contains_key(*key) { &a } else { &b };
        let visit = side.visit(key).expect("a kept visit is on one side");
        let parent = side
            .surviving_from(visit.parent, &kept)
            .map(|parent| index[&parent])
            .or(root);
        if parent.is_none() {
            root = Some(at as u32);
        }
        visits.push(TrailVisit {
            parent,
            forward: None,
            seen_ms: a
                .visit(key)
                .into_iter()
                .chain(b.visit(key))
                .map(|visit| visit.seen_ms)
                .max()
                .unwrap_or(visit.at_ms),
            ..visit.clone()
        });
    }
    for (at, key) in order.iter().enumerate() {
        let next = [a.forward(key), b.forward(key)]
            .into_iter()
            .flatten()
            .filter_map(|(seen, next)| Some((seen, next.filter(|next| kept.contains(next))?)))
            .max();
        visits[at].forward = next
            .map(|(_, next)| index[&next])
            .filter(|next| visits[*next as usize].parent == Some(at as u32));
    }

    let landed = |side: &Side| {
        side.surviving_from(side.trail.current, &kept).map(|key| {
            let seen = side.visit(&key).map_or(0, |visit| visit.seen_ms);
            (seen, key)
        })
    };
    let current = if b.current() == base.current() {
        landed(&a).or_else(|| landed(&b))
    } else if a.current() == base.current() {
        landed(&b).or_else(|| landed(&a))
    } else {
        landed(&a).max(landed(&b))
    }
    .map(|(_, key)| index[&key])
    .or_else(|| (visits.len() as u32).checked_sub(1));

    let mut step = current;
    let mut hops = 0;
    while let Some(at) = step
        && hops <= visits.len()
    {
        let parent = visits[at as usize].parent;
        if let Some(parent) = parent {
            visits[parent as usize].forward = Some(at);
        }
        step = parent;
        hops += 1;
    }

    NodeTrail {
        node_id: ours.node_id.clone(),
        visits,
        origin: root,
        current,
        opened_by: ours.opened_by.clone().max(theirs.opened_by.clone()),
        opened_from: ours.opened_from.clone().max(theirs.opened_from.clone()),
    }
    .ordered()
}
