//! The builder accepts owned records. The live graph owns shared action
//! descriptions; neither the lookup cache nor allocation identity is data.
use crate::{
    AdvertisedAction, BoundsRelationship, ContentHash, PresentationCapability, PresentationCodec,
    PresentationKey, PresentationOffer, PresentationSemantics, SemanticRole,
};
use hest::declarations::{Catalog, Kind, Reference};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    ops::{Deref, DerefMut},
    sync::{Arc, OnceLock, Weak},
};

// A list can share individual descriptions with different lists. Keep
// contiguous owned records only for callers requesting a Vec or editing.
#[derive(Clone, Debug, Default)]
struct Set {
    indexed: Vec<Arc<AdvertisedAction>>,
    owned: OnceLock<Vec<AdvertisedAction>>,
    links: BTreeMap<usize, Reference>,
}
impl Set {
    fn len(&self) -> usize {
        self.owned.get().map_or(self.indexed.len(), Vec::len)
    }
    fn at(&self, i: usize) -> &AdvertisedAction {
        if let Some(v) = self.owned.get() {
            &v[i]
        } else {
            &self.indexed[i]
        }
    }
    fn contiguous(&self) -> &Vec<AdvertisedAction> {
        self.owned
            .get_or_init(|| self.indexed.iter().map(|a| a.as_ref().clone()).collect())
    }
}
impl PartialEq for Set {
    fn eq(&self, other: &Self) -> bool {
        self.links == other.links
            && self.len() == other.len()
            && (0..self.len()).all(|i| self.at(i) == other.at(i))
    }
}
impl Eq for Set {}
impl Hash for Set {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.links.hash(state);
        self.len().hash(state);
        for i in 0..self.len() {
            self.at(i).hash(state);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Linked {
    actions: Vec<AdvertisedAction>,
    links: BTreeMap<usize, Reference>,
}

/// Explicit `share` for immutable consumers. Dereferencing gives the
/// original list, so existing callers asking for its owned clone keep it.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct SharedActions(Arc<Set>);

impl SharedActions {
    pub(crate) fn indexed(items: Vec<Arc<AdvertisedAction>>) -> Self {
        Self(Arc::new(Set {
            indexed: items,
            ..Default::default()
        }))
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn get(&self, at: usize) -> Option<&AdvertisedAction> {
        (at < self.len()).then(|| self.0.at(at))
    }
    pub fn first(&self) -> Option<&AdvertisedAction> {
        self.get(0)
    }
    pub fn iter(
        &self,
    ) -> impl ExactSizeIterator<Item = &AdvertisedAction> + DoubleEndedIterator + Clone {
        (0..self.len()).map(|i| self.0.at(i))
    }
    pub fn to_vec(&self) -> Vec<AdvertisedAction> {
        self.iter().cloned().collect()
    }
    pub fn share(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
    pub fn shares_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn reference(&self, at: usize) -> Option<&Reference> {
        self.0.links.get(&at)
    }
    pub fn has_links(&self) -> bool {
        !self.0.links.is_empty()
    }

    /// A raw link is never a saved binding. Check its declared meaning,
    /// schema and effect against the admitted catalog before exposing it.
    pub fn verified<'a>(
        &'a self,
        at: usize,
        catalog: &Catalog,
        admitted: &hest::declarations::Provider,
        expected: &AdvertisedAction,
    ) -> Option<&'a Reference> {
        let key = self.reference(at)?;
        let action = self.get(at)?;
        let d = catalog.inspect(key)?;
        if action != expected
            || admitted.operation != *key
            || admitted.signature != d.signature
            || !catalog.admitted(admitted)
        {
            return None;
        }
        match &d.signature.kind {
            Kind::Command { input, effect, .. }
                if input == &action.payload_schema && *effect == action.effect.into() =>
            {
                Some(key)
            },
            _ => None,
        }
    }

    /// # Errors
    /// Refuses a dangling index or unqualified operation.
    pub fn link(&mut self, at: usize, key: Reference) -> Result<(), &'static str> {
        if at >= self.len() || key.namespace().is_none() {
            return Err("invalid semantic link");
        }
        Arc::make_mut(&mut self.0).links.insert(at, key);
        Ok(())
    }

    fn intern(
        &mut self,
        cache: &mut HashMap<u64, Weak<Set>>,
        items: &mut HashMap<u64, Weak<AdvertisedAction>>,
    ) {
        let mut h = DefaultHasher::new();
        self.0.hash(&mut h);
        let id = h.finish();
        if let Some(old) = cache.get(&id).and_then(Weak::upgrade)
            && old == self.0
        {
            self.0 = old;
        } else {
            let set = Arc::make_mut(&mut self.0);
            if let Some(owned) = set.owned.take() {
                set.indexed = owned.into_iter().map(Arc::new).collect();
            }
            for (index, action) in set.indexed.iter_mut().enumerate() {
                let mut h = DefaultHasher::new();
                (set.links.get(&index), action.as_ref()).hash(&mut h);
                let hash = h.finish();
                if let Some(previous) = items.get(&hash).and_then(Weak::upgrade)
                    && previous.as_ref() == action.as_ref()
                {
                    *action = previous;
                } else {
                    items.insert(hash, Arc::downgrade(action));
                }
            }
            cache.insert(id, Arc::downgrade(&self.0));
        }
    }
}

impl From<Vec<AdvertisedAction>> for SharedActions {
    fn from(actions: Vec<AdvertisedAction>) -> Self {
        Self(Arc::new(Set {
            owned: OnceLock::from(actions),
            ..Default::default()
        }))
    }
}
impl Deref for SharedActions {
    type Target = Vec<AdvertisedAction>;
    fn deref(&self) -> &Self::Target {
        self.0.contiguous()
    }
}
impl DerefMut for SharedActions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let set = Arc::make_mut(&mut self.0);
        // Any mutation can change what an ordinal denotes.
        set.links.clear();
        set.contiguous();
        set.indexed.clear();
        set.owned.get_mut().expect("materialized for edit")
    }
}
impl<'a> IntoIterator for &'a SharedActions {
    type Item = &'a AdvertisedAction;
    type IntoIter = ActionsIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        ActionsIter(self, 0..self.len())
    }
}
pub struct ActionsIter<'a>(&'a SharedActions, std::ops::Range<usize>);
impl<'a> Iterator for ActionsIter<'a> {
    type Item = &'a AdvertisedAction;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.get(self.1.next()?)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.1.size_hint()
    }
}
impl ExactSizeIterator for ActionsIter<'_> {}
impl DoubleEndedIterator for ActionsIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.get(self.1.next_back()?)
    }
}
impl<'a> IntoIterator for &'a mut SharedActions {
    type Item = &'a mut AdvertisedAction;
    type IntoIter = std::slice::IterMut<'a, AdvertisedAction>;
    fn into_iter(self) -> Self::IntoIter {
        self.deref_mut().iter_mut()
    }
}
impl IntoIterator for SharedActions {
    type Item = AdvertisedAction;
    type IntoIter = std::vec::IntoIter<AdvertisedAction>;
    fn into_iter(self) -> Self::IntoIter {
        let set = Arc::unwrap_or_clone(self.0);
        set.owned
            .into_inner()
            .unwrap_or_else(|| set.indexed.into_iter().map(Arc::unwrap_or_clone).collect())
            .into_iter()
    }
}
impl Serialize for SharedActions {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.has_links() && s.is_human_readable() {
            use serde::ser::SerializeStruct;
            let mut object = s.serialize_struct("Set", 2)?;
            object.serialize_field("actions", &self.iter().collect::<Vec<_>>())?;
            object.serialize_field("links", &self.0.links)?;
            return object.end();
        }
        if self.has_links() {
            return Err(serde::ser::Error::custom(
                "semantic link requires projection 1.4",
            ));
        }
        s.collect_seq(self.iter())
    }
}
impl<'de> Deserialize<'de> for SharedActions {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            #[derive(Deserialize)]
            #[serde(untagged)]
            enum Human {
                Legacy(Vec<AdvertisedAction>),
                Linked(Linked),
            }
            return match Human::deserialize(d)? {
                Human::Legacy(actions) => Ok(actions.into()),
                Human::Linked(set) => {
                    let mut actions = Self::from(set.actions);
                    for (i, key) in set.links {
                        actions.link(i, key).map_err(serde::de::Error::custom)?
                    }
                    Ok(actions)
                },
            };
        }
        Vec::deserialize(d).map(Self::from)
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedSemantics {
    pub label: String,
    pub role: SemanticRole,
    pub bounds: BoundsRelationship,
    pub actions: SharedActions,
}
impl Clone for SharedSemantics {
    fn clone(&self) -> Self {
        Self {
            label: self.label.clone(),
            role: self.role,
            bounds: self.bounds,
            actions: self.actions.share(),
        }
    }
}
impl From<PresentationSemantics> for SharedSemantics {
    fn from(s: PresentationSemantics) -> Self {
        Self {
            label: s.label,
            role: s.role,
            bounds: s.bounds,
            actions: s.actions.into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedOffer {
    pub codec: PresentationCodec,
    pub resource: ContentHash,
    pub byte_size: u64,
    pub requires: PresentationCapability,
    pub semantics: SharedSemantics,
}
impl From<PresentationOffer> for SharedOffer {
    fn from(o: PresentationOffer) -> Self {
        Self {
            codec: o.codec,
            resource: o.resource,
            byte_size: o.byte_size,
            requires: o.requires,
            semantics: o.semantics.into(),
        }
    }
}

type Rows = BTreeMap<PresentationKey, Vec<SharedOffer>>;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(transparent)]
pub struct Offers {
    rows: Rows,
    #[serde(skip)]
    cache: HashMap<u64, Weak<Set>>,
    #[serde(skip)]
    items: HashMap<u64, Weak<AdvertisedAction>>,
}
impl PartialEq for Offers {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows
    }
}
impl Eq for Offers {}
impl Offers {
    pub fn insert<O: Into<SharedOffer>>(
        &mut self,
        key: PresentationKey,
        offers: Vec<O>,
    ) -> Option<Vec<SharedOffer>> {
        let mut rows = offers.into_iter().map(Into::into).collect::<Vec<_>>();
        for o in &mut rows {
            o.semantics.actions.intern(&mut self.cache, &mut self.items)
        }
        if self.cache.len() > self.rows.len().saturating_mul(2).saturating_add(64)
            && self.cache.len().is_multiple_of(64)
        {
            self.cache.retain(|_, v| v.strong_count() > 0);
            self.items.retain(|_, v| v.strong_count() > 0)
        }
        self.rows.insert(key, rows)
    }

    /// Already shared by the profile table, without rebuilding the cache.
    pub(crate) fn put(&mut self, key: PresentationKey, offers: Vec<SharedOffer>) {
        self.rows.insert(key, offers);
    }
}
impl Deref for Offers {
    type Target = Rows;
    fn deref(&self) -> &Rows {
        &self.rows
    }
}
impl DerefMut for Offers {
    fn deref_mut(&mut self) -> &mut Rows {
        &mut self.rows
    }
}
impl<'a> IntoIterator for &'a Offers {
    type Item = (&'a PresentationKey, &'a Vec<SharedOffer>);
    type IntoIter = std::collections::btree_map::Iter<'a, PresentationKey, Vec<SharedOffer>>;
    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}
impl<'a> IntoIterator for &'a mut Offers {
    type Item = (&'a PresentationKey, &'a mut Vec<SharedOffer>);
    type IntoIter = std::collections::btree_map::IterMut<'a, PresentationKey, Vec<SharedOffer>>;
    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter_mut()
    }
}
impl IntoIterator for Offers {
    type Item = (PresentationKey, Vec<SharedOffer>);
    type IntoIter = std::collections::btree_map::IntoIter<PresentationKey, Vec<SharedOffer>>;
    fn into_iter(self) -> Self::IntoIter {
        self.rows.into_iter()
    }
}
impl<O: Into<SharedOffer>> FromIterator<(PresentationKey, Vec<O>)> for Offers {
    fn from_iter<I: IntoIterator<Item = (PresentationKey, Vec<O>)>>(rows: I) -> Self {
        let mut map = Self::default();
        for (key, v) in rows {
            map.insert(key, v);
        }
        map
    }
}
impl<O: Into<SharedOffer>> From<BTreeMap<PresentationKey, Vec<O>>> for Offers {
    fn from(m: BTreeMap<PresentationKey, Vec<O>>) -> Self {
        m.into_iter().collect()
    }
}
impl<'de> Deserialize<'de> for Offers {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Collect;
        impl<'de> serde::de::Visitor<'de> for Collect {
            type Value = Offers;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("presentation offers")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut a: A) -> Result<Offers, A::Error> {
                let mut map = Offers::default();
                while let Some((key, offers)) =
                    a.next_entry::<PresentationKey, Vec<SharedOffer>>()?
                {
                    if map.insert(key, offers).is_some() {
                        return Err(serde::de::Error::custom("duplicate presentation key"));
                    }
                }
                Ok(map)
            }
        }
        d.deserialize_map(Collect)
    }
}

impl<O: Into<SharedOffer>, const N: usize> From<[(PresentationKey, Vec<O>); N]> for Offers {
    fn from(rows: [(PresentationKey, Vec<O>); N]) -> Self {
        rows.into_iter().collect()
    }
}
