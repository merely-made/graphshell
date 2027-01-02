//! Independently versioned document transfer. Compress only after scope.
//! A page, card, capture or subsequent reading never borrows these numbers.
use super::*;
use crate::{
    budget::{self, Limits, Meter},
    envelope::{self, EnvelopeError},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Original,
    LocalTables,
}
type ResultOf<T> = Result<T, EnvelopeError>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct V2 {
    version: u16,
    body: Body,
}
#[derive(Serialize, Deserialize)]
enum Body {
    Inline(Reading),
    Tables(Table),
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    edition: Edition,
    #[serde(deserialize_with = "budget::table")]
    profiles: Vec<(String, BTreeSet<String>)>,
    #[serde(deserialize_with = "budget::table")]
    parts: Vec<Row>,
    #[serde(deserialize_with = "budget::table")]
    relations: Vec<(String, String)>,
    #[serde(deserialize_with = "budget::table")]
    edges: Vec<Link>,
    roots: Vec<String>,
    limitations: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    profile: u32,
    id: String,
    label: String,
    text: Option<String>,
    assets: Vec<String>,
    roles: Vec<Role>,
    native_id: Option<String>,
    selectors: Vec<Selector>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    profile: u32,
    id: String,
    from: String,
    to: String,
    order: u64,
}

fn index<T: Clone + Ord>(keys: &mut BTreeMap<T, u32>, table: &mut Vec<T>, key: T) -> ResultOf<u32> {
    let next = u32::try_from(table.len())
        .map_err(|_| EnvelopeError::Payload("document index overflow".into()))?;
    Ok(*keys.entry(key.clone()).or_insert_with(|| {
        table.push(key);
        next
    }))
}

fn pack(r: &Reading) -> ResultOf<Table> {
    let mut t = Table {
        edition: r.edition.clone(),
        profiles: vec![],
        parts: Vec::with_capacity(r.parts.len()),
        relations: vec![],
        edges: Vec::with_capacity(r.edges.len()),
        roots: r.roots.clone(),
        limitations: r.limitations.clone(),
    };
    let mut kinds = BTreeMap::new();
    for p in &r.parts {
        let profile = index(
            &mut kinds,
            &mut t.profiles,
            (p.kind.clone(), p.actions.clone()),
        )?;
        t.parts.push(Row {
            profile,
            id: p.id.clone(),
            label: p.label.clone(),
            text: p.text.clone(),
            assets: p.assets.clone(),
            roles: p.roles.clone(),
            native_id: p.native_id.clone(),
            selectors: p.selectors.clone(),
        });
    }
    let mut links = BTreeMap::new();
    for e in &r.edges {
        let profile = index(
            &mut links,
            &mut t.relations,
            (e.kind.clone(), e.evidence.clone()),
        )?;
        t.edges.push(Link {
            profile,
            id: e.id.clone(),
            from: e.from.clone(),
            to: e.to.clone(),
            order: e.order,
        });
    }
    Ok(t)
}

fn unpack(t: Table, m: &mut Meter) -> ResultOf<Reading> {
    use crate::vocabulary::references;
    references(&t.profiles, t.parts.iter().map(|p| p.profile))?;
    references(&t.relations, t.edges.iter().map(|e| e.profile))?;
    let mut r = Reading::new(t.edition);
    r.roots = t.roots;
    r.limitations = t.limitations;
    for p in t.parts {
        let (kind, actions) = &t.profiles[p.profile as usize];
        m.charge(size_of::<Part>() + kind.len())?;
        m.work(actions.len())?;
        for action in actions {
            m.charge(size_of::<String>() + action.len())?
        }
        r.parts.push(Part {
            kind: kind.clone(),
            actions: actions.clone(),
            id: p.id,
            label: p.label,
            text: p.text,
            assets: p.assets,
            roles: p.roles,
            native_id: p.native_id,
            selectors: p.selectors,
        });
    }
    for e in t.edges {
        let (kind, evidence) = &t.relations[e.profile as usize];
        m.charge(size_of::<Edge>() + kind.len() + evidence.len())?;
        r.edges.push(Edge {
            kind: kind.clone(),
            evidence: evidence.clone(),
            id: e.id,
            from: e.from,
            to: e.to,
            order: e.order,
        })
    }
    Ok(r)
}

/// Pass the format accepted by this reader, independently of projection minor.
pub fn encode(r: &Reading, format: Format) -> ResultOf<Vec<u8>> {
    r.validate().map_err(EnvelopeError::Payload)?;
    if format == Format::Original {
        return envelope::payload_bytes(r);
    }
    let table = V2 {
        version: 2,
        body: Body::Tables(pack(r)?),
    };
    let inline = V2 {
        version: 2,
        body: Body::Inline(r.clone()),
    };
    let size = |v: &V2| envelope::count(&envelope::value(v)?);
    envelope::payload_bytes(if size(&table)? < size(&inline)? {
        &table
    } else {
        &inline
    })
}

/// A malformed V2 never falls back to the unversioned transport.
pub fn decode(bytes: &[u8], format: Format, limits: Limits) -> ResultOf<Reading> {
    let mut meter = Meter::new(bytes.len(), limits)?;
    let reading = match format {
        Format::Original => envelope::strict(bytes)?,
        Format::LocalTables => {
            let frame: V2 = meter.decode(bytes.len(), || envelope::strict(bytes))?;
            if frame.version != 2 {
                return Err(EnvelopeError::Payload(
                    "wrong document transfer version".into(),
                ));
            }
            match frame.body {
                Body::Inline(r) => r,
                Body::Tables(t) => unpack(t, &mut meter)?,
            }
        },
    };
    meter.work(reading.parts.len())?;
    meter.work(reading.edges.len())?;
    reading.validate().map_err(EnvelopeError::Payload)?;
    Ok(reading)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_readings_preserve_order_and_rebuild_after_scope() {
        let mut r = Reading::new(Edition::new("owner", "private", "1", "page"));
        let mut root = Part::new("root", "private-kind", "private-label").role("private-role");
        root.actions.insert("private-action".into());
        r.push(None, root);
        for i in 0..500 {
            r.push(
                Some("root"),
                Part::new(i.to_string(), "cell", "private-sibling"),
            );
        }
        r.edges.reverse();
        let old = encode(&r, Format::Original).unwrap();
        let packed = encode(&r, Format::LocalTables).unwrap();
        assert!(packed.len() < old.len());
        for (bytes, version) in [(&old, Format::Original), (&packed, Format::LocalTables)] {
            assert_eq!(
                decode(bytes, version, Limits::for_input(bytes.len())).unwrap(),
                r
            );
        }
        assert!(decode(&old, Format::LocalTables, Limits::for_input(old.len())).is_err());
        let cut = r
            .scope(
                &BTreeMap::from([("root".into(), "x".into())]),
                Edition::new("peer", "page", "1", "shared"),
            )
            .unwrap();
        let bytes = encode(&cut, Format::LocalTables).unwrap();
        assert!(!bytes.windows(7).any(|s| s == b"private"));
        assert_eq!(
            decode(&bytes, Format::LocalTables, Limits::for_input(bytes.len())).unwrap(),
            cut
        );
    }
}
