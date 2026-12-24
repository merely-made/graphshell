use std::collections::{BTreeMap, BTreeSet, HashMap};

use hodograph::{
    BindingSnapshot, EntryPrivacy, EntrySnapshot, OwnerSnapshot, TransitionKind, TransitionRecord,
    VisitSnapshot,
};
use rkyv::{Archive, Deserialize, Serialize};

use super::{NodeHistoryOwner, SharedNavigationMemory, Snapshot};

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct VisitRef {
    pub node_id: String,
    pub url: String,
    pub at_ms: u64,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct TrailVisit {
    pub url: String,
    pub at_ms: u64,
    pub transition: Option<TransitionKind>,
    pub parent: Option<u32>,
    pub forward: Option<u32>,
    pub seen_ms: u64,
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct NodeTrail {
    pub node_id: String,
    pub visits: Vec<TrailVisit>,
    pub origin: Option<u32>,
    pub current: Option<u32>,
    pub opened_by: Option<String>,
    pub opened_from: Option<VisitRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MalformedTrail(pub &'static str);

fn slot(index: usize) -> u32 {
    u32::try_from(index).expect("a trail holds fewer than 2^32 visits")
}

impl NodeTrail {
    pub fn is_empty(&self) -> bool {
        self.visits.is_empty() && self.opened_by.is_none() && self.opened_from.is_none()
    }

    pub fn check(&self) -> Result<(), MalformedTrail> {
        let len = self.visits.len();
        let held = |index: Option<u32>| index.is_none_or(|index| (index as usize) < len);
        for (at, visit) in self.visits.iter().enumerate() {
            if visit.parent.is_some_and(|parent| parent as usize >= at) {
                return Err(MalformedTrail("a visit precedes the one it came from"));
            }
            if visit.forward.is_some_and(|next| {
                self.visits
                    .get(next as usize)
                    .is_none_or(|next| next.parent != Some(slot(at)))
            }) {
                return Err(MalformedTrail(
                    "forward names a visit that did not come from here",
                ));
            }
        }
        if !held(self.origin) || !held(self.current) {
            return Err(MalformedTrail("the trail names a visit it does not hold"));
        }
        if self.origin.is_none() != self.visits.is_empty()
            || self.current.is_none() != self.visits.is_empty()
        {
            return Err(MalformedTrail(
                "a trail with visits has a first and a current one",
            ));
        }
        if self
            .origin
            .is_some_and(|origin| self.visits[origin as usize].parent.is_some())
        {
            return Err(MalformedTrail("the first visit came from another"));
        }
        Ok(())
    }

    pub fn remap_ids(&mut self, swap: &dyn Fn(&mut String)) {
        swap(&mut self.node_id);
        self.opened_by.iter_mut().for_each(swap);
        if let Some(from) = &mut self.opened_from {
            swap(&mut from.node_id);
        }
    }

    pub(super) fn ordered(mut self) -> Self {
        let len = self.visits.len();
        let mut placed: Vec<Option<(u64, usize)>> = vec![None; len];
        for start in 0..len {
            let mut chain = Vec::new();
            let mut cursor = Some(start);
            while let Some(at) = cursor {
                if placed[at].is_some() || chain.len() > len {
                    break;
                }
                chain.push(at);
                cursor = self.visits[at].parent.map(|parent| parent as usize);
            }
            let mut above = cursor.and_then(|at| placed[at]);
            for at in chain.into_iter().rev() {
                let own = self.visits[at].at_ms;
                let place = above.map_or((own, 0), |(time, depth)| (time.max(own), depth + 1));
                placed[at] = Some(place);
                above = Some(place);
            }
        }
        let mut order: Vec<usize> = (0..len).collect();
        order.sort_by(|&a, &b| {
            let (x, y) = (&self.visits[a], &self.visits[b]);
            placed[a]
                .cmp(&placed[b])
                .then_with(|| x.at_ms.cmp(&y.at_ms))
                .then_with(|| x.url.cmp(&y.url))
                .then_with(|| kind(x.transition).cmp(&kind(y.transition)))
                .then_with(|| x.seen_ms.cmp(&y.seen_ms))
        });
        let mut moved = vec![0u32; len];
        for (to, from) in order.iter().enumerate() {
            moved[*from] = slot(to);
        }
        let shift = |index: Option<u32>| index.map(|index| moved[index as usize]);
        self.visits = order
            .iter()
            .map(|from| {
                let mut visit = self.visits[*from].clone();
                visit.parent = shift(visit.parent);
                visit.forward = shift(visit.forward);
                visit
            })
            .collect();
        self.origin = shift(self.origin);
        self.current = shift(self.current);
        self
    }
}

pub(super) fn kind(transition: Option<TransitionKind>) -> Option<u8> {
    transition.map(|transition| transition as u8)
}

fn owner_id(owner: &NodeHistoryOwner) -> &str {
    let NodeHistoryOwner::Node(id) = owner;
    id
}

impl SharedNavigationMemory {
    pub fn trails(&self) -> BTreeMap<String, NodeTrail> {
        let Snapshot {
            entries,
            visits,
            owners,
        } = &self.snapshot;
        let mut holder = vec![None; visits.len()];
        for (at, owner) in owners.iter().enumerate() {
            for visit in &owner.owned_visits {
                holder[*visit] = Some(at);
            }
        }
        let named = |visit: usize| {
            holder[visit].map(|at| VisitRef {
                node_id: owner_id(&owners[at].identity).to_string(),
                url: entries[visits[visit].entry].payload.clone(),
                at_ms: visits[visit].created_at_ms,
            })
        };
        let mut within = vec![None; visits.len()];
        owners
            .iter()
            .enumerate()
            .map(|(at, owner)| {
                let owned: Vec<usize> = owner
                    .owned_visits
                    .iter()
                    .copied()
                    .filter(|visit| holder[*visit] == Some(at))
                    .collect();
                for (index, visit) in owned.iter().enumerate() {
                    within[*visit] = Some(slot(index));
                }
                let local = |visit: Option<usize>| {
                    visit
                        .filter(|visit| holder[*visit] == Some(at))
                        .and_then(|visit| within[visit])
                };
                let trail = NodeTrail {
                    node_id: owner_id(&owner.identity).to_string(),
                    visits: owned
                        .iter()
                        .map(|&index| {
                            let visit = &visits[index];
                            let binding = visit.bindings.iter().find(|binding| binding.owner == at);
                            TrailVisit {
                                url: entries[visit.entry].payload.clone(),
                                at_ms: visit.created_at_ms,
                                transition: visit.inbound.map(|inbound| inbound.kind),
                                parent: local(visit.parent),
                                forward: binding
                                    .and_then(|binding| binding.forward_child)
                                    .filter(|next| visits[*next].parent == Some(index))
                                    .and_then(|next| local(Some(next))),
                                seen_ms: binding
                                    .map_or(visit.created_at_ms, |b| b.last_accessed_at_ms),
                            }
                        })
                        .collect(),
                    origin: local(owner.origin),
                    current: local(owner.current),
                    opened_by: owner
                        .creator
                        .map(|creator| owner_id(&owners[creator].identity).to_string()),
                    opened_from: owner
                        .pending_origin_parent
                        .or_else(|| owner.origin.and_then(|origin| visits[origin].parent))
                        .and_then(named),
                };
                (trail.node_id.clone(), trail.ordered())
            })
            .collect()
    }

    pub fn set_trails(&mut self, trails: &[NodeTrail]) -> Result<bool, MalformedTrail> {
        for trail in trails {
            trail.check()?;
        }
        let mut held = self.trails();
        let mut order: Vec<String> = self
            .snapshot
            .owners
            .iter()
            .map(|owner| owner_id(&owner.identity).to_string())
            .collect();
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        let mut changed = false;
        for trail in trails {
            let was = held.insert(trail.node_id.clone(), trail.clone());
            if was.as_ref() == Some(trail) {
                continue;
            }
            changed = true;
            match was {
                Some(was) => {
                    for visit in was.visits {
                        *counts.entry(visit.url).or_default() -= 1;
                    }
                },
                None => order.push(trail.node_id.clone()),
            }
            for visit in &trail.visits {
                *counts.entry(visit.url.clone()).or_default() += 1;
            }
        }
        if changed {
            self.snapshot = self.rebuilt(&order, &held, &counts);
        }
        Ok(changed)
    }

    fn rebuilt(
        &self,
        order: &[String],
        trails: &BTreeMap<String, NodeTrail>,
        counts: &BTreeMap<String, i64>,
    ) -> Snapshot {
        let mut entries: Vec<EntrySnapshot<String, String>> = Vec::new();
        let mut entry_at: HashMap<&str, usize> = HashMap::new();
        let visited: BTreeSet<&str> = trails
            .values()
            .flat_map(|trail| trail.visits.iter().map(|visit| visit.url.as_str()))
            .collect();
        for entry in &self.snapshot.entries {
            let change = counts.get(&entry.key).copied();
            if change.is_some() && !visited.contains(entry.key.as_str()) {
                continue;
            }
            let mut entry_now = entry.clone();
            entry_now.visit_count = entry
                .visit_count
                .saturating_add_signed(change.unwrap_or_default());
            entry_at.insert(&entry.key, entries.len());
            entries.push(entry_now);
        }

        let owner_at: HashMap<&str, usize> = order
            .iter()
            .enumerate()
            .map(|(at, id)| (id.as_str(), at))
            .collect();
        let mut starts = Vec::with_capacity(order.len());
        let mut total = 0;
        for id in order {
            starts.push(total);
            total += trails[id].visits.len();
        }
        let find = |wanted: &VisitRef| {
            let at = *owner_at.get(wanted.node_id.as_str())?;
            trails[&wanted.node_id]
                .visits
                .iter()
                .position(|visit| visit.at_ms == wanted.at_ms && visit.url == wanted.url)
                .map(|index| starts[at] + index)
        };

        let mut visits: Vec<VisitSnapshot<()>> = Vec::with_capacity(total);
        let mut owners = Vec::with_capacity(order.len());
        let mut opened = Vec::new();
        for (at, id) in order.iter().enumerate() {
            let trail = &trails[id];
            let start = starts[at];
            let global = |index: Option<u32>| index.map(|index| start + index as usize);
            for visit in &trail.visits {
                let entry = *entry_at.entry(&visit.url).or_insert_with(|| {
                    entries.push(EntrySnapshot {
                        key: visit.url.clone(),
                        payload: visit.url.clone(),
                        first_seen_at_ms: visit.at_ms,
                        last_seen_at_ms: visit.at_ms,
                        visit_count: counts
                            .get(&visit.url)
                            .map_or(0, |count| u64::try_from(*count).unwrap_or(0)),
                        privacy: EntryPrivacy::LocalOnly,
                    });
                    entries.len() - 1
                });
                let entry_now = &mut entries[entry];
                entry_now.first_seen_at_ms = entry_now.first_seen_at_ms.min(visit.at_ms);
                entry_now.last_seen_at_ms = entry_now.last_seen_at_ms.max(visit.at_ms);
                visits.push(VisitSnapshot {
                    entry,
                    parent: global(visit.parent),
                    children: Vec::new(),
                    created_at_ms: visit.at_ms,
                    context: (),
                    inbound: visit.transition.map(|kind| TransitionRecord {
                        kind,
                        at_ms: visit.at_ms,
                    }),
                    bindings: vec![BindingSnapshot {
                        owner: at,
                        forward_child: global(visit.forward),
                        last_accessed_at_ms: visit.seen_ms,
                    }],
                });
            }
            let from = trail.opened_from.as_ref().and_then(find);
            let origin = global(trail.origin);
            if let (Some(from), Some(origin)) = (from, origin) {
                opened.push((from, origin, at));
            }
            owners.push(OwnerSnapshot {
                identity: NodeHistoryOwner::Node(id.clone()),
                origin,
                current: global(trail.current),
                creator: trail
                    .opened_by
                    .as_deref()
                    .and_then(|creator| owner_at.get(creator).copied()),
                pending_origin_parent: if origin.is_none() { from } else { None },
                owned_visits: (start..start + trail.visits.len()).collect(),
            });
        }
        for (from, origin, owner) in opened {
            visits[origin].parent = Some(from);
            let at_ms = visits[origin].created_at_ms;
            visits[from].bindings.push(BindingSnapshot {
                owner,
                forward_child: Some(origin),
                last_accessed_at_ms: at_ms,
            });
        }
        for index in 0..visits.len() {
            if let Some(parent) = visits[index].parent {
                visits[parent].children.push(index);
            }
            visits[index].bindings.sort_by_key(|binding| binding.owner);
        }
        Snapshot {
            entries,
            visits,
            owners,
        }
    }
}
