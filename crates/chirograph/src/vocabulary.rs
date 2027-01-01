//! Projection 1.4. The key table and every reference are local to one
//! authenticated payload. The logical API never exposes table positions.
use crate::*;
use envelope::{EnvelopeError, payload_bytes};
use hest::declarations::Reference;
use std::collections::HashMap;

mod changes;
mod frames;
mod scene;
pub(crate) use changes::{decode_diff, encode_diff};
pub(crate) use frames::{decode_frame, encode_frame, frame_size};

type Error = EnvelopeError;
type ResultOf<T> = Result<T, Error>;
fn bad(message: &str) -> Error {
    Error::Payload(message.into())
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    action: AdvertisedAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    operation: Option<Reference>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile<A> {
    codec: PresentationCodec,
    requires: PresentationCapability,
    role: SemanticRole,
    bounds: BoundsRelationship,
    #[serde(
        deserialize_with = "budget::table",
        bound(deserialize = "A:Deserialize<'de>")
    )]
    actions: Vec<A>,
}

impl<A> Profile<A> {
    fn map<B>(&self, f: impl FnMut(&A) -> B) -> Profile<B> {
        Profile {
            codec: self.codec.clone(),
            requires: self.requires,
            role: self.role,
            bounds: self.bounds,
            actions: self.actions.iter().map(f).collect(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Descriptions {
    Inline(#[serde(deserialize_with = "budget::table")] Vec<Profile<Definition>>),
    Tables {
        #[serde(deserialize_with = "budget::table")]
        actions: Vec<Definition>,
        #[serde(deserialize_with = "budget::table")]
        profiles: Vec<Profile<u32>>,
        #[serde(deserialize_with = "budget::table")]
        uses: Vec<u32>,
    },
}

/// The row order and the profile-use order coincide. Thus a malformed
/// cardinality cannot be disguised by a missing/default profile number.
#[derive(Debug, Serialize, Deserialize)]
struct Row(String, ContentHash, u64);

#[derive(Default)]
struct Builder {
    actions: Vec<Definition>,
    profiles: Vec<Profile<u32>>,
    uses: Vec<u32>,
    action_index: HashMap<Definition, u32>,
    profile_index: HashMap<Profile<u32>, u32>,
    recent: Option<(SharedActions, u32)>,
}

fn intern<T: Clone + Eq + std::hash::Hash>(
    v: &mut Vec<T>,
    index: &mut HashMap<T, u32>,
    item: T,
) -> ResultOf<u32> {
    if let Some(i) = index.get(&item) {
        return Ok(*i);
    }
    let i = u32::try_from(v.len()).map_err(|_| bad("table index overflow"))?;
    index.insert(item.clone(), i);
    v.push(item);
    Ok(i)
}

/// The preferred unsigned integer and array length for a count use the
/// same head width. Ask the existing encoder at each width transition.
fn header(n: usize) -> ResultOf<usize> {
    Ok(payload_bytes(&n)?.len())
}
fn add(total: &mut usize, bytes: usize) -> ResultOf<()> {
    *total = total
        .checked_add(bytes)
        .ok_or_else(|| bad("size overflow"))?;
    Ok(())
}

impl Builder {
    fn rows(&mut self, offers: &[SharedOffer]) -> ResultOf<Vec<Row>> {
        let mut rows = Vec::with_capacity(offers.len());
        for o in offers {
            let s = &o.semantics;
            if let Some((actions, id)) = &self.recent
                && actions.shares_with(&s.actions)
            {
                let p = &self.profiles[*id as usize];
                if p.codec == o.codec
                    && p.requires == o.requires
                    && p.role == s.role
                    && p.bounds == s.bounds
                {
                    self.uses.push(*id);
                    rows.push(Row(s.label.clone(), o.resource, o.byte_size));
                    continue;
                }
            }
            let mut actions = Vec::with_capacity(s.actions.len());
            for (at, action) in s.actions.iter().enumerate() {
                actions.push(intern(
                    &mut self.actions,
                    &mut self.action_index,
                    Definition {
                        action: action.clone(),
                        operation: s.actions.reference(at).cloned(),
                    },
                )?);
            }
            let profile = Profile {
                codec: o.codec.clone(),
                requires: o.requires,
                role: s.role,
                bounds: s.bounds,
                actions,
            };
            let id = intern(&mut self.profiles, &mut self.profile_index, profile)?;
            self.recent = Some((s.actions.share(), id));
            self.uses.push(id);
            rows.push(Row(s.label.clone(), o.resource, o.byte_size));
        }
        Ok(rows)
    }

    fn finish(self) -> ResultOf<Descriptions> {
        let Self {
            actions,
            profiles,
            uses,
            ..
        } = self;
        let expand = |p: &Profile<u32>| p.map(|id| actions[*id as usize].clone());
        // The uses and inline vectors have the same count. Compare all
        // other bytes, including the tags. Never construct both frames.
        let mut inline = payload_bytes(&Descriptions::Inline(vec![]))?.len();
        let mut tables = payload_bytes(&Descriptions::Tables {
            actions: vec![],
            profiles: vec![],
            uses: vec![],
        })?
        .len();
        add(&mut tables, header(actions.len())? - 1)?;
        add(&mut tables, header(profiles.len())? - 1)?;
        for a in &actions {
            add(&mut tables, payload_bytes(a)?.len())?
        }
        let mut sizes = Vec::with_capacity(profiles.len());
        for (id, p) in profiles.iter().enumerate() {
            add(&mut tables, payload_bytes(p)?.len())?;
            sizes.push((payload_bytes(&expand(p))?.len(), header(id)?));
        }
        for idx in &uses {
            let (full, reference) = sizes[*idx as usize];
            add(&mut inline, full)?;
            add(&mut tables, reference)?;
        }
        if tables < inline {
            Ok(Descriptions::Tables {
                actions,
                profiles,
                uses,
            })
        } else {
            Ok(Descriptions::Inline(
                uses.into_iter()
                    .map(|i| expand(&profiles[i as usize]))
                    .collect(),
            ))
        }
    }
}

struct Decoded {
    codec: PresentationCodec,
    requires: PresentationCapability,
    role: SemanticRole,
    bounds: BoundsRelationship,
    actions: SharedActions,
}

impl Decoded {
    fn new(p: Profile<Definition>) -> ResultOf<Self> {
        let (actions, links): (Vec<_>, Vec<_>) = p
            .actions
            .into_iter()
            .map(|d| (d.action, d.operation))
            .unzip();
        let mut actions = SharedActions::from(actions);
        for (i, key) in links.into_iter().enumerate() {
            if let Some(key) = key {
                actions.link(i, key).map_err(bad)?
            }
        }
        Self::with_actions(p.codec, p.requires, p.role, p.bounds, actions)
    }

    fn with_actions(
        codec: PresentationCodec,
        requires: PresentationCapability,
        role: SemanticRole,
        bounds: BoundsRelationship,
        actions: SharedActions,
    ) -> ResultOf<Self> {
        if !presentation::compatible(&codec, requires) {
            return Err(bad("codec capability mismatch"));
        }
        Ok(Self {
            codec,
            requires,
            role,
            bounds,
            actions,
        })
    }
    fn row(&self, Row(label, resource, byte_size): Row) -> SharedOffer {
        SharedOffer {
            codec: self.codec.clone(),
            resource,
            byte_size,
            requires: self.requires,
            semantics: SharedSemantics {
                label,
                role: self.role,
                bounds: self.bounds,
                actions: self.actions.share(),
            },
        }
    }
}

struct Reader {
    profiles: Vec<Decoded>,
    uses: std::vec::IntoIter<u32>,
}

/// First-use numbering is deterministic. Check reachability, uniqueness
/// and range before following any table reference.
pub(crate) fn references<T: Eq + std::hash::Hash>(
    table: &[T],
    refs: impl Iterator<Item = u32>,
) -> ResultOf<()> {
    let mut seen = 0usize;
    for i in refs.map(|i| i as usize) {
        if i > seen || i >= table.len() {
            return Err(bad("bad local reference"));
        }
        if i == seen {
            seen += 1
        }
    }
    if seen != table.len() || table.iter().collect::<std::collections::HashSet<_>>().len() != seen {
        return Err(bad("duplicate or unused definition"));
    }
    Ok(())
}

impl Reader {
    fn new(values: Descriptions, limits: &mut budget::Meter) -> ResultOf<Self> {
        let (profiles, uses) = match values {
            Descriptions::Inline(ps) => {
                limits.rows(ps.len())?;
                let n = u32::try_from(ps.len()).map_err(|_| bad("profile count overflow"))?;
                (
                    ps.into_iter()
                        .map(Decoded::new)
                        .collect::<ResultOf<Vec<_>>>()?,
                    (0..n).collect(),
                )
            },
            Descriptions::Tables {
                actions,
                profiles,
                uses,
            } => {
                limits.rows(uses.len())?;
                references(&profiles, uses.iter().copied())?;
                references(
                    &actions,
                    profiles.iter().flat_map(|p| p.actions.iter().copied()),
                )?;
                let definitions = actions
                    .into_iter()
                    .map(|d| (std::sync::Arc::new(d.action), d.operation))
                    .collect::<Vec<_>>();
                let profiles = profiles
                    .into_iter()
                    .map(|p| {
                        let mut items = Vec::new();
                        items
                            .try_reserve_exact(p.actions.len())
                            .map_err(|_| bad("action capacity"))?;
                        for &id in &p.actions {
                            let (_, link) = &definitions[id as usize];
                            limits.charge(size_of::<std::sync::Arc<AdvertisedAction>>())?;
                            if let Some(key) = link {
                                limits
                                    .charge(size_of::<Reference>().saturating_add(key.id.len()))?;
                            }
                            items.push(definitions[id as usize].0.clone());
                        }
                        let mut actions = SharedActions::indexed(items);
                        for (i, &id) in p.actions.iter().enumerate() {
                            if let Some(key) = &definitions[id as usize].1 {
                                actions.link(i, key.clone()).map_err(bad)?;
                            }
                        }
                        Decoded::with_actions(p.codec, p.requires, p.role, p.bounds, actions)
                    })
                    .collect::<ResultOf<Vec<_>>>()?;
                (profiles, uses)
            },
        };
        // Charge expanded work, not just the number of unique actions.
        for &i in &uses {
            let p = &profiles[i as usize];
            limits.work(p.actions.len())?;
            if let PresentationCodec::ImageV1 { mime_type } = &p.codec {
                limits.charge(mime_type.len())?;
            }
        }
        Ok(Self {
            profiles,
            uses: uses.into_iter(),
        })
    }
    fn rows(&mut self, rows: Vec<Row>) -> ResultOf<Vec<SharedOffer>> {
        if rows.len() > self.uses.len() {
            return Err(bad("missing profile"));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(rows.len())
            .map_err(|_| bad("offer capacity"))?;
        for row in rows {
            let id = self.uses.next().ok_or_else(|| bad("missing profile"))?;
            out.push(self.profiles[id as usize].row(row));
        }
        Ok(out)
    }
    fn finish(mut self) -> ResultOf<()> {
        if self.uses.next().is_some() {
            Err(bad("unused profile use"))
        } else {
            Ok(())
        }
    }
}

fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[cfg(test)]
mod tests;
