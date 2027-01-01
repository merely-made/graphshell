//! Edition-scoped document readings. Wire data only; readers own native handles.
//! Part IDs outlive paint passes. An inclusion path names uses in the document,
//! never copies of the same subject drawn by a host.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod index;
pub mod wire;
pub use index::{Binding, Bound, Cursor, Index, Page, Query, Resolution};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edition {
    pub owner: String,
    pub resource: String,
    pub revision: String,
    pub profile: String,
    pub representation: String,
    /// Present only for live observations.
    pub generation: Option<u64>,
}

impl Edition {
    pub fn new(
        owner: impl Into<String>,
        resource: impl Into<String>,
        revision: impl Into<String>,
        profile: impl Into<String>,
    ) -> Self {
        Self {
            owner: owner.into(),
            resource: resource.into(),
            revision: revision.into(),
            profile: profile.into(),
            representation: "supplied".into(),
            generation: None,
        }
    }

    pub fn same_source(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.resource == other.resource
            && self.profile == other.profile
            && self.representation == other.representation
    }
}

/// Coordinates are in the named space, not the current device viewport.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Selector {
    Text {
        unit: String,
        start: u64,
        end: u64,
        quote: String,
        prefix: String,
        suffix: String,
    },
    Region {
        space: String,
        x: i64,
        y: i64,
        width: u64,
        height: u64,
    },
    Time {
        track: String,
        start: u64,
        end: u64,
        rate: u64,
    },
    Native {
        scheme: String,
        value: String,
    },
}

impl Selector {
    #[must_use]
    pub fn valid(&self) -> bool {
        match self {
            Self::Text {
                unit, start, end, ..
            } => !unit.is_empty() && start < end,
            Self::Region {
                space,
                x,
                y,
                width,
                height,
            } => {
                !space.is_empty()
                    && *width > 0
                    && *height > 0
                    && x.checked_add_unsigned(*width).is_some()
                    && y.checked_add_unsigned(*height).is_some()
            },
            Self::Time {
                track,
                start,
                end,
                rate,
            } => !track.is_empty() && start < end && *rate > 0,
            Self::Native { scheme, value } => !scheme.is_empty() && !value.is_empty(),
        }
    }

    /// Translate a local selection to UTF-8 without rounding split surrogates or bytes.
    pub fn excerpt<'a>(&self, text: &'a str) -> Option<&'a str> {
        let Self::Text {
            unit,
            start,
            end,
            quote,
            ..
        } = self
        else {
            return None;
        };
        fn byte(s: &str, unit: &str, index: u64) -> Option<usize> {
            let n = usize::try_from(index).ok()?;
            if unit == "utf8" {
                return s.is_char_boundary(n).then_some(n);
            }
            let mut p = 0usize;
            for (i, c) in s.char_indices() {
                if p == n {
                    return Some(i);
                }
                p += match unit {
                    "utf16" => c.len_utf16(),
                    "scalar" => 1,
                    _ => return None,
                };
            }
            (n == p).then_some(s.len())
        }
        let result = text.get(byte(text, unit, *start)?..byte(text, unit, *end)?)?;
        (!result.is_empty() && (quote.is_empty() || quote == result)).then_some(result)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub edition: Edition,
    pub part: String,
    pub inclusion: Vec<String>,
    pub selectors: Vec<Selector>,
}

impl Target {
    pub fn part(edition: &Edition, part: impl Into<String>) -> Self {
        Self {
            edition: edition.clone(),
            part: part.into(),
            inclusion: vec![],
            selectors: vec![],
        }
    }

    /// The reader owns the descriptor table. Only its lookup key goes to the view.
    pub fn selection(&self) -> Result<crate::SelectionTarget, String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        Ok(crate::SelectionTarget {
            kind: "document.target/v1".into(),
            id: blake3::hash(&bytes).to_hex().to_string(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub name: String,
    pub evidence: String,
    pub inferred: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub text: Option<String>,
    pub assets: Vec<String>,
    pub roles: Vec<Role>,
    /// Set only when the owner guarantees identity across revisions.
    pub native_id: Option<String>,
    pub selectors: Vec<Selector>,
    pub actions: BTreeSet<String>,
}
impl Part {
    pub fn new(id: impl Into<String>, kind: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            label: label.into(),
            text: None,
            assets: vec![],
            roles: vec![],
            native_id: None,
            selectors: vec![],
            actions: ["inspect", "link", "tag", "annotate"]
                .into_iter()
                .map(String::from)
                .collect(),
        }
    }
    #[must_use]
    pub fn role(mut self, name: &str) -> Self {
        self.roles.push(Role {
            name: name.to_owned(),
            evidence: self.kind.clone(),
            inferred: false,
        });
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub order: u64,
    pub evidence: String,
}

impl Edge {
    pub fn structural(&self) -> bool {
        matches!(self.kind.as_str(), "contains" | "includes")
    }
}

/// Parts have a canonical source order, independent of user arrangement.
/// Edges may form cycles. Roots are explicit to support cyclic graphs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub version: u16,
    pub edition: Edition,
    pub parts: Vec<Part>,
    pub edges: Vec<Edge>,
    pub roots: Vec<String>,
    pub limitations: Vec<String>,
}

impl Reading {
    pub fn new(edition: Edition) -> Self {
        Self {
            version: 1,
            edition,
            parts: vec![],
            edges: vec![],
            roots: vec![],
            limitations: vec![],
        }
    }
    pub fn push(&mut self, parent: Option<&str>, part: Part) {
        if let Some(parent) = parent {
            self.connect(parent, &part.id, "contains");
        } else {
            self.roots.push(part.id.clone());
        }
        self.parts.push(part);
    }
    pub fn connect(&mut self, from: &str, to: &str, kind: &str) {
        self.edges.push(Edge {
            id: format!("e{}", self.edges.len()),
            from: from.into(),
            to: to.into(),
            kind: kind.into(),
            order: self.edges.len() as u64,
            evidence: self.edition.profile.clone(),
        });
    }
    /// Validate before registering an external reading. Callers bound wire sizes separately.
    pub fn validate(&self) -> Result<(), String> {
        Index::new(self).map(|_| ())
    }
    pub fn contains(&self, t: &Target) -> bool {
        Index::new(self).is_ok_and(|index| index.contains(t))
    }

    /// Materialize approved WHOLE parts into a fresh scope. A partial passage must
    /// first be captured as its own part. Never copy source selectors, native
    /// paths, labels, private roles/evidence, edge IDs or sibling offsets.
    /// Text and every referenced asset still require preview/approval.
    pub fn scope(
        &self,
        approved: &BTreeMap<String, String>,
        edition: Edition,
    ) -> Result<Self, String> {
        self.validate()?;
        if approved.is_empty() || approved.values().collect::<BTreeSet<_>>().len() != approved.len()
        {
            return Err("empty or ambiguous disclosure".into());
        }
        let mut out = Reading::new(edition);
        let mut incoming = BTreeSet::new();
        for p in &self.parts {
            let Some(id) = approved.get(&p.id) else {
                continue;
            };
            let mut copy = Part::new(id, "selection", format!("Part {}", out.parts.len() + 1));
            copy.text.clone_from(&p.text);
            for a in &p.assets {
                let Some(public) = approved.get(a) else {
                    return Err("unapproved dependency".into());
                };
                copy.assets.push(public.clone());
            }
            out.parts.push(copy);
        }
        if out.parts.len() != approved.len() {
            return Err("unknown disclosure member".into());
        }
        let mut edges: Vec<_> = self.edges.iter().collect();
        edges.sort_by_key(|e| e.order);
        for edge in edges {
            if let (Some(from), Some(to)) = (approved.get(&edge.from), approved.get(&edge.to)) {
                if edge.structural() {
                    incoming.insert(to.clone());
                }
                out.connect(
                    from,
                    to,
                    if edge.structural() {
                        &edge.kind
                    } else {
                        "link"
                    },
                );
            }
        }
        for p in &out.parts {
            if !incoming.contains(&p.id)
                || self.roots.iter().any(|r| approved.get(r) == Some(&p.id))
            {
                out.roots.push(p.id.clone());
            }
        }
        out.ensure_roots();
        out.validate()?;
        Ok(out)
    }

    /// Expose disconnected cycles, including cycles orphaned by a disclosure boundary.
    pub fn ensure_roots(&mut self) {
        let mut children = BTreeMap::<_, Vec<_>>::new();
        for e in self.edges.iter().filter(|e| e.structural()) {
            children.entry(e.from.as_str()).or_default().push(&e.to);
        }
        let mut seen = BTreeSet::new();
        let mut pending: Vec<_> = self.roots.clone();
        let mut parts = self.parts.iter();
        loop {
            while let Some(id) = pending.pop() {
                if seen.insert(id.clone())
                    && let Some(list) = children.get(id.as_str())
                {
                    pending.extend(list.iter().map(|v| (*v).clone()));
                }
            }
            let Some(next) = parts.find(|p| !seen.contains(&p.id)) else {
                break;
            };
            self.roots.push(next.id.clone());
            pending.push(next.id.clone());
        }
    }
}
#[cfg(test)]
mod tests;
