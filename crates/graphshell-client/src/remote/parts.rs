//! Negotiated document-part capability of one admitted graph. Callers supply
//! already scoped readings; private source handles never enter this protocol.
const MAX_TEXT: usize = 4096;
use chirograph::{
    ContentHash, Revision, SceneEpoch,
    document::{Reading, Target},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

mod transfer;
pub use transfer::{Download, MAX_TRANSFER, PACKET_BYTES, packets};

pub const INTENT: &str = "graphshell.coop.parts/v1";
pub const SCHEMA: &str = "graphshell.coop/PartCommand/v1";
pub type Person = [u8; 32];

/// Additional rights never follow from a pre-existing invitation (D17).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    pub point: bool,
    pub contribute: bool,
    pub annotate: bool,
    pub arrange: bool,
    pub retain: bool,
    pub export: bool,
}
impl Permissions {
    pub const OWNER: Self = Self {
        point: true,
        contribute: true,
        annotate: true,
        arrange: true,
        retain: true,
        export: true,
    };
    pub fn check(self, write: bool) -> Result<(), String> {
        if !write && (self.contribute || self.annotate || self.arrange) {
            return Err("only editors can contribute, annotate or arrange".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub person: Person,
    pub editor: bool,
    pub permissions: Permissions,
    pub expires: u64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    Live,
    Deposit,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terms {
    pub mode: Mode,
    pub point: bool,
    pub retain: bool,
    pub export: bool,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub reading: Reading,
    pub credit: String,
    #[serde(with = "transfer::assets")]
    pub assets: BTreeMap<String, Vec<u8>>,
}
impl Selection {
    pub fn validate(&self) -> Result<(), String> {
        self.reading.validate()?;
        if self.credit.trim().is_empty()
            || self.credit.len() > MAX_TEXT
            || self.reading.parts.is_empty()
        {
            return Err("readable content and approved attribution required".into());
        }
        if self.reading.edition.generation.is_some()
            || self.reading.parts.iter().any(|p| p.native_id.is_some())
        {
            return Err("private source identity cannot travel with a selection".into());
        }
        let mut required = BTreeSet::new();
        let containers: BTreeSet<_> = self
            .reading
            .edges
            .iter()
            .filter(|e| e.structural())
            .map(|e| &e.from)
            .collect();
        for part in &self.reading.parts {
            if part.selectors.iter().any(|selector| {
                matches!(selector,
                chirograph::document::Selector::Text{prefix,suffix,..}
                    if !prefix.is_empty() || !suffix.is_empty())
            }) {
                return Err("a disclosed passage cannot carry private match context".into());
            }
            if part.text.as_deref().is_none_or(str::is_empty)
                && part.assets.is_empty()
                && !containers.contains(&part.id)
            {
                return Err("an empty reference is not a reading".into());
            }
            required.extend(part.assets.iter());
        }
        if !required.into_iter().eq(self.assets.keys()) || self.assets.values().any(Vec::is_empty) {
            return Err("selection differs from approved dependency inventory".into());
        }
        Ok(())
    }
    pub fn resolves(&self, target: &Target) -> bool {
        use chirograph::document::Selector;
        // Never use a Point to send arbitrary surrounding text or opaque handles.
        target.selectors.iter().all(|selector| match selector {
            Selector::Text { prefix, suffix, .. } => prefix.is_empty() && suffix.is_empty(),
            _ => true,
        }) && self.reading.contains(target)
    }
}

/// An item can change only by publication of another reviewed revision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub item: Uuid,
    pub revision: Uuid,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub key: Key,
    pub target: Target,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Relation {
    Link(String),
    Tag(String),
    Annotation(String),
    Group(String),
    Arrangement(Vec<[i64; 2]>),
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Association {
    pub id: Uuid,
    pub actor: Person,
    pub anchors: Vec<Anchor>,
    pub kind: Relation,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub actor: Person,
    pub anchor: Anchor,
    pub expires: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub key: Key,
    pub contributor: Person,
    pub credit: String,
    pub terms: Terms,
    pub resource: ContentHash,
    pub bytes: u64,
    pub available: bool,
    pub newer: bool,
    /// Only the contributor receives the approval list.
    pub audience: Option<BTreeSet<Person>>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub version: u16,
    pub actor: Person,
    pub owner: Person,
    pub participants: Vec<Member>,
    pub permissions: Permissions,
    pub items: Vec<Item>,
    pub associations: Vec<Association>,
    pub points: Vec<Point>,
}
impl View {
    pub fn item(&self, key: Key) -> Result<&Item, String> {
        self.items
            .iter()
            .find(|item| item.key == key)
            .ok_or_else(|| "unavailable contribution".into())
    }
    pub fn can_retain(&self, key: Key) -> bool {
        self.permissions.retain && self.item(key).is_ok_and(|i| i.terms.retain)
    }
    pub fn can_export(&self, key: Key) -> bool {
        self.permissions.export && self.item(key).is_ok_and(|i| i.terms.export)
    }
    pub fn can_point(&self, key: Key) -> bool {
        self.permissions.point && self.item(key).is_ok_and(|i| i.terms.point && i.available)
    }
    // Only an admitted person's visible state is part of its concurrency token.
    // Ephemeral pointing cannot cause a curation conflict.
    pub fn stamp(&self) -> Result<ContentHash, String> {
        digest(&(
            self.version,
            self.actor,
            self.owner,
            &self.participants,
            self.permissions,
            &self.items,
            &self.associations,
        ))
    }
}

pub fn digest(value: &impl Serialize) -> Result<ContentHash, String> {
    chirograph::wire::encode(value)
        .map(|bytes| ContentHash::of(&bytes))
        .map_err(|e| e.to_string())
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub key: Key,
    pub person: Person,
    pub allow: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Action {
    Publish(Box<Publication>),
    Authorize {
        key: Key,
        export: bool,
    },
    Newer(Key),
    Withdraw(Key),
    Approve(Vec<Approval>),
    Associate {
        anchors: Vec<Anchor>,
        kind: Relation,
    },
    Undo(Uuid),
    Point {
        anchor: Anchor,
        expires: u64,
    },
    StopPointing,
    EndSession,
    /// Serve the exact previously approved live reading again after disconnect.
    Resume {
        key: Key,
        selection: Box<Selection>,
    },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub key: Key,
    pub replaces: Option<Key>,
    pub terms: Terms,
    pub selection: Selection,
    pub audience: BTreeSet<Person>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub graph: Uuid,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    pub request: Uuid,
    pub observed: ContentHash,
    pub action: Action,
}
/// Only the already-disclosed selection view of a graph. Web pages need
/// neither a graph backend nor the participant's source documents.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub graph: Uuid,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    pub parts: View,
}
impl Room {
    pub fn parts(&self) -> Result<&View, String> {
        (self.parts.version == 1)
            .then_some(&self.parts)
            .ok_or_else(|| "peer does not support document parts".into())
    }
    pub fn part_command(&self, action: Action) -> Result<Command, String> {
        Ok(Command {
            graph: self.graph,
            epoch: self.epoch,
            revision: self.revision,
            request: Uuid::new_v4(),
            observed: self.parts()?.stamp()?,
            action,
        })
    }
    pub fn preview(
        &self,
        selection: Selection,
        terms: Terms,
        audience: BTreeSet<Person>,
        replaces: Option<Key>,
    ) -> Result<Preview, String> {
        selection.validate()?;
        let view = self.parts()?;
        if !view.permissions.contribute {
            return Err("contribution not permitted".into());
        }
        if let Some(k) = replaces
            && view.item(k)?.contributor != view.actor
        {
            return Err("not your contribution".into());
        }
        if !audience.contains(&view.actor)
            || !audience.contains(&view.owner)
            || !audience
                .iter()
                .all(|p| *p == view.owner || view.participants.iter().any(|m| m.person == *p))
        {
            return Err(
                "include the contributor and collection host; check current membership".into(),
            );
        }
        let key = Key {
            item: replaces.map_or_else(Uuid::new_v4, |k| k.item),
            revision: Uuid::new_v4(),
        };
        let publication = Publication {
            key,
            replaces,
            terms,
            selection,
            audience,
        };
        let command = self.part_command(Action::Publish(Box::new(publication)))?;
        Ok(Preview(command))
    }
}

/// Local only. Dropping it emits no command, data or notice.
#[derive(Clone, Debug)]
pub struct Preview(Command);
impl Preview {
    pub fn publication(&self) -> &Publication {
        match &self.0.action {
            Action::Publish(p) => p,
            _ => unreachable!(),
        }
    }
    pub fn confirm(self, current: &Room) -> Result<Command, String> {
        if self.0.graph != current.graph
            || self.0.epoch != current.epoch
            || self.0.revision != current.revision
            || self.0.observed != current.parts()?.stamp()?
        {
            return Err("audience or collection changed; preview again".into());
        }
        Ok(self.0)
    }
}

/// Local attention policy. Following never changes another person's camera.
#[derive(Clone, Debug, Default)]
pub struct Attention {
    pub following: Option<Person>,
}
impl Attention {
    pub fn followed<'a>(&self, view: &'a View, now: u64) -> Option<&'a Anchor> {
        let person = self.following?;
        view.points
            .iter()
            .find(|p| p.actor == person && p.expires > now)
            .map(|p| &p.anchor)
    }
}
