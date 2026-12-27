use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub parent: Option<String>,
    pub relation: Option<String>,
    pub role: Option<String>,
    pub text: Option<String>,
    pub all: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    edition: Edition,
    query: Query,
    generation: u64,
    offset: usize,
}

pub struct Page<'a> {
    pub items: Vec<(&'a Part, Option<&'a Edge>)>,
    pub next: Option<Cursor>,
    pub scanned: usize,
    pub available: usize,
    pub limitations: &'a [String],
}

/// Maintained by the owner; independent of expansion and view visibility.
pub struct Index<'a> {
    doc: &'a Reading,
    parts: BTreeMap<&'a str, &'a Part>,
    edges: BTreeMap<&'a str, &'a Edge>,
    children: BTreeMap<&'a str, Vec<&'a Edge>>,
    identities: BTreeMap<&'a str, &'a Part>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Binding {
    Fixed,
    Following,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bound {
    pub exact: Target,
    pub binding: Binding,
    pub native_id: Option<String>,
    pub quote: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Exact(Target),
    Candidate(Target),
    Ambiguous,
    Missing,
    Unavailable,
    Refused,
}

impl Bound {
    pub fn resolve(&self, source: Result<Option<&Index<'_>>, ()>) -> Resolution {
        let index = match source {
            Ok(Some(i)) => i,
            Ok(None) => return Resolution::Unavailable,
            Err(()) => return Resolution::Refused,
        };
        if self.exact.edition == index.doc.edition {
            return if index.contains(&self.exact) {
                Resolution::Exact(self.exact.clone())
            } else {
                Resolution::Missing
            };
        }
        if self.binding == Binding::Fixed || !self.exact.edition.same_source(&index.doc.edition) {
            return Resolution::Unavailable;
        }
        let mut target = self.exact.clone();
        target.edition = index.doc.edition.clone();
        if let Some(identity) = &self.native_id {
            let Some(p) = index.identities.get(identity.as_str()) else {
                return Resolution::Missing;
            };
            target.part.clone_from(&p.id);
            // Inclusion edge IDs are edition-local by default, as are range offsets.
            if !index.contains(&target) {
                return Resolution::Missing;
            }
            if target.inclusion.is_empty() && target.selectors.is_empty() {
                return Resolution::Exact(target);
            }
            return Resolution::Candidate(target);
        }
        if let Some(quote) = self.quote.as_deref().filter(|s| !s.is_empty()) {
            let mut matches = index
                .doc
                .parts
                .iter()
                .filter_map(|p| Some((p, p.text.as_deref()?)))
                .flat_map(|(p, text)| text.match_indices(quote).map(move |(pos, _)| (p, pos)));
            let Some((part, start)) = matches.next() else {
                return Resolution::Missing;
            };
            if matches.next().is_some() {
                return Resolution::Ambiguous;
            }
            target.part.clone_from(&part.id);
            target.selectors = vec![Selector::Text {
                unit: "utf8".into(),
                start: start as u64,
                end: (start + quote.len()) as u64,
                quote: quote.to_string(),
                prefix: String::new(),
                suffix: String::new(),
            }];
        }
        if index.contains(&target) {
            Resolution::Candidate(target)
        } else {
            Resolution::Missing
        }
    }
}

impl<'a> Index<'a> {
    pub fn new(doc: &'a Reading) -> Result<Self, String> {
        let ed = &doc.edition;
        if doc.version != 1
            || [
                &ed.owner,
                &ed.resource,
                &ed.profile,
                &ed.revision,
                &ed.representation,
            ]
            .iter()
            .any(|s| s.is_empty())
        {
            return Err("unknown reading or incomplete edition".into());
        }
        let mut this = Self {
            doc,
            parts: BTreeMap::new(),
            edges: BTreeMap::new(),
            children: BTreeMap::new(),
            identities: BTreeMap::new(),
        };
        for p in &doc.parts {
            if p.id.is_empty()
                || p.kind.is_empty()
                || this.parts.insert(&p.id, p).is_some()
                || !p.selectors.iter().all(Selector::valid)
                || p.native_id
                    .as_deref()
                    .is_some_and(|id| id.is_empty() || this.identities.insert(id, p).is_some())
            {
                return Err("invalid or duplicate part".into());
            }
        }
        for e in &doc.edges {
            if e.id.is_empty()
                || e.kind.is_empty()
                || this.edges.insert(&e.id, e).is_some()
                || !this.parts.contains_key(e.from.as_str())
                || !this.parts.contains_key(e.to.as_str())
            {
                return Err("invalid relationship".into());
            }
            this.children.entry(&e.from).or_default().push(e);
        }
        for edges in this.children.values_mut() {
            edges.sort_by_key(|e| e.order)
        }
        let mut seen = BTreeSet::new();
        let mut pending: Vec<_> = doc.roots.iter().map(String::as_str).collect();
        if pending.iter().collect::<BTreeSet<_>>().len() != pending.len() {
            return Err("duplicate root".into());
        }
        while let Some(id) = pending.pop() {
            if !this.parts.contains_key(id) {
                return Err("missing root".into());
            }
            if seen.insert(id) {
                pending.extend(
                    this.edges_from(id)
                        .iter()
                        .filter(|e| e.structural())
                        .map(|e| e.to.as_str()),
                );
            }
        }
        if seen.len() != this.parts.len() {
            return Err("unreachable part".into());
        }
        Ok(this)
    }

    pub fn part(&self, id: &str) -> Option<&'a Part> {
        self.parts.get(id).copied()
    }
    pub fn edges_from(&self, id: &str) -> &[&'a Edge] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }
    pub fn contains(&self, t: &Target) -> bool {
        if t.edition != self.doc.edition {
            return false;
        }
        let Some(part) = self.part(&t.part) else {
            return false;
        };
        let mut prev = None;
        for id in &t.inclusion {
            let Some(edge) = self.edges.get(id.as_str()) else {
                return false;
            };
            if !edge.structural() || prev.is_some_and(|p| p != edge.from.as_str()) {
                return false;
            }
            prev = Some(edge.to.as_str());
        }
        if prev.is_some_and(|p| p != t.part) {
            return false;
        }
        t.selectors.iter().all(|s| {
            s.valid()
                && match s {
                    Selector::Text { .. } => part
                        .text
                        .as_deref()
                        .is_some_and(|text| s.excerpt(text).is_some()),
                    Selector::Native { .. } => part.selectors.contains(s),
                    Selector::Region { .. } | Selector::Time { .. } => {
                        part.selectors.iter().any(|parent| within(s, parent))
                    },
                }
        })
    }

    /// Limit work as well as matches. A sparse search may return an empty
    /// page with a continuation; dropping that cursor cancels further work.
    pub fn page(
        &self,
        query: &Query,
        cursor: Option<&Cursor>,
        generation: u64,
        budget: usize,
    ) -> Result<Page<'a>, String> {
        if budget == 0
            || cursor.is_some_and(|c| {
                c.generation != generation || c.edition != self.doc.edition || c.query != *query
            })
        {
            return Err("cancelled or stale document request".into());
        }
        let mut offset = cursor.map_or(0, |c| c.offset);
        let children = if let Some(parent) = &query.parent {
            if self.part(parent).is_none() {
                return Err("unknown parent".into());
            }
            Some(self.edges_from(parent))
        } else {
            None
        };
        let available = children.map_or_else(
            || {
                if query.all {
                    self.doc.parts.len()
                } else {
                    self.doc.roots.len()
                }
            },
            <[&Edge]>::len,
        );
        let mut items = vec![];
        let stop = available.min(offset.saturating_add(budget));
        let scanned = stop.saturating_sub(offset);
        let needle = query.text.as_ref().map(|t| t.to_lowercase());
        while offset < stop {
            let n = offset;
            offset += 1;
            let (p, edge) = if let Some(edges) = children {
                let e = edges[n];
                if !query
                    .relation
                    .as_ref()
                    .map_or_else(|| e.structural(), |r| r == "*" || *r == e.kind)
                {
                    continue;
                }
                (self.parts[e.to.as_str()], Some(e))
            } else if query.all {
                (&self.doc.parts[n], None)
            } else {
                (self.parts[self.doc.roots[n].as_str()], None)
            };
            if query
                .role
                .as_ref()
                .is_some_and(|role| !p.roles.iter().any(|r| r.name == *role))
            {
                continue;
            }
            if needle.as_ref().is_some_and(|s| {
                !p.label.to_lowercase().contains(s)
                    && !p
                        .text
                        .as_ref()
                        .is_some_and(|t| t.to_lowercase().contains(s))
            }) {
                continue;
            }
            items.push((p, edge));
        }
        let next = (offset < available).then(|| Cursor {
            edition: self.doc.edition.clone(),
            query: query.clone(),
            generation,
            offset,
        });
        Ok(Page {
            items,
            next,
            scanned,
            available,
            limitations: &self.doc.limitations,
        })
    }
}

fn within(s: &Selector, parent: &Selector) -> bool {
    match (s, parent) {
        (
            Selector::Region {
                space,
                x,
                y,
                width,
                height,
            },
            Selector::Region {
                space: b,
                x: l,
                y: t,
                width: w,
                height: h,
            },
        ) => {
            space == b
                && x >= l
                && y >= t
                && x.checked_add_unsigned(*width) <= l.checked_add_unsigned(*w)
                && y.checked_add_unsigned(*height) <= t.checked_add_unsigned(*h)
        },
        (
            Selector::Time {
                track,
                start,
                end,
                rate,
            },
            Selector::Time {
                track: b,
                start: s,
                end: e,
                rate: r,
            },
        ) => track == b && rate == r && start >= s && end <= e,
        _ => false,
    }
}
