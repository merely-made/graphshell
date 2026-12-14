// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Production host contract over a real directory, epoch sealer and Pandect
//! owner. The four inputs come from producer snapshots, not a Knot session.
use super::*;
use eidetic::{
    ManifestId, NoFetcher, PrivacyClass,
    custody::{CustodyScope, save_scoped_payload},
    manifest::load_manifest,
    resolve_sealed_blob,
};
use mere::checkpoint::{Scope, Syntax};
use muniment::DirectoryBackend;
use pandect::document::{
    Profile,
    owner::{Admission, Owner, Request, Retained},
    profile::schema,
};
use std::sync::Arc;
use uuid::Uuid;

const SCOPE: CustodyScope = CustodyScope::Persona([8; 32]);

fn seal(key: u8) -> sporran::WalletEpochSealer {
    sporran::WalletEpochSealer::from_epoch(
        pandect::PersonaId(Uuid::from_u128(14)),
        sporran::KeyEpochId(Uuid::from_u128(16)),
        &[key; 32],
    )
}
fn owner(db: &mut DirectoryBackend) -> Owner<'_> {
    Owner {
        store: db,
        sealer: Arc::new(seal(12)),
        scope: SCOPE,
        privacy: PrivacyClass::LocalOnly,
        quota: 1 << 22,
        authorize: &|_| Ok(()),
    }
}

struct Domain<'a> {
    store: &'a mut DirectoryBackend,
    opening: Showing,
    graph: Context,
    held: Option<ManifestId>,
    swap: Option<&'static str>,
}
impl Authority for Domain<'_> {
    type Ticket = Uuid;
    fn current(&self, showing: &Showing) -> bool {
        &self.opening == showing
    }
    fn select(&self, revision: Revision) -> Result<Capture, String> {
        let mut c = revision.with_context(self.graph.clone(), Profile::default().revision)?;
        if let Some(id) = self.held {
            c.dependencies.insert("revision".into(), id);
        }
        match self.swap {
            Some("assets") => c.assets.clear(),
            Some("facets") => c.owned_facets.clear(),
            Some("baseline") => c.baseline = Baseline::NeverSaved,
            _ => (),
        }
        Ok(c)
    }
    fn admit(&mut self, showing: &Showing, trigger: Trigger, c: Capture) -> Result<Uuid, String> {
        let id = Uuid::new_v4();
        let req = Request {
            id,
            author: "fixture".into(),
            authority: "owner".into(),
            claimant: SCOPE,
            parents: Default::default(),
            at_ms: 1,
            trigger,
            label: String::new(),
        };
        let current = self.current(showing);
        pollster::block_on(
            owner(self.store).prepare(req, &c, None, |_, b| current && b == &showing.binding),
        )?;
        Ok(id)
    }
}
#[derive(Default)]
struct Log(Option<Retained>);
impl Admission for Log {
    fn admit_once(&mut self, event: &Retained) -> Result<(), String> {
        assert_eq!(self.0.get_or_insert_with(|| event.clone()), event);
        Ok(())
    }
}

fn context() -> Context {
    Context::import_rdf(
        "<urn:doc> <urn:status> \"draft\" <urn:record> .\n",
        Syntax::NQuads,
        Scope {
            domain: "desk".into(),
            revision: "graph/7".into(),
            selection: "doc".into(),
            history: false,
            vocabularies: Default::default(),
        },
    )
    .unwrap()
}
fn revision(format: &str, working: Source) -> Revision {
    Revision {
        showing: Showing {
            binding: Binding {
                domain: "desk".into(),
                document: Uuid::new_v4(),
                generation: 1,
                format: format.into(),
                showing: "urn:doc".into(),
                resource: "urn:record".into(),
            },
            instance: "tile".into(),
        },
        working,
        baseline: Baseline::SameAsWorking,
        owned_facets: BTreeMap::from([(
            "title".into(),
            Part {
                schema: schema("text/plain"),
                bytes: b"Old title".to_vec(),
            },
        )]),
        assets: BTreeMap::from([(
            "icon".into(),
            Part {
                schema: schema("application/octet-stream"),
                bytes: vec![0, 255],
            },
        )]),
    }
}

fn reopen(format: &str) {
    let dir = tempfile::tempdir().unwrap();
    let mut db = DirectoryBackend::open(dir.path()).unwrap();
    let graph = context();
    let mut held = None;
    let mut required = BTreeMap::from([("source".into(), schema(format))]);
    let native = match format {
        "application/octet-stream" => vec![0, 0xff, 0xfe, 13, 10, 0],
        "text/html" => {
            required.insert("css/site.css".into(), schema("text/css"));
            b"<link rel=stylesheet href=css/site.css>".to_vec()
        },
        "mere.attributed-context/v1" => graph.encode().unwrap(),
        "text/plain" => pollster::block_on(async {
            let id = save_scoped_payload(
                &mut db,
                Some(&seal(12)),
                SCOPE,
                schema(format),
                b"immutable vault revision",
                PrivacyClass::LocalOnly,
            )
            .await
            .unwrap();
            held = Some(id);
            let m = load_manifest(&mut db, id).await.unwrap().unwrap();
            assert!(
                resolve_sealed_blob(&mut db, &mut NoFetcher, None, &m)
                    .await
                    .is_err()
            );
            resolve_sealed_blob(&mut db, &mut NoFetcher, Some(&seal(12)), &m)
                .await
                .unwrap()
        }),
        _ => unreachable!(),
    };
    let mut live = revision(format, Source::single(schema(format), native.clone()));
    let layout = SourceLayout {
        entry: "source".into(),
        required,
        assets: BTreeMap::from([("icon".into(), schema("application/octet-stream"))]),
    };
    let opening = live.showing.clone();
    let mut domain = Domain {
        store: &mut db,
        opening: opening.clone(),
        graph: graph.clone(),
        held,
        swap: None,
    };
    let keep = |live: &Revision, domain: &mut Domain<'_>, metadata_dirty| {
        capture(
            &DocumentParts {
                revision: live,
                layout: &layout,
                metadata_dirty,
            },
            domain,
            &opening,
            Trigger::DirtyClose,
            &Triggers::default(),
            0,
        )
    };
    if format == "text/html" {
        assert!(keep(&live, &mut domain, true).is_err());
        live.working.parts.insert(
            "css/site.css".into(),
            Part {
                schema: schema("text/css"),
                bytes: b"body{color:green}".to_vec(),
            },
        );
    }
    assert_eq!(keep(&live, &mut domain, false).unwrap(), None);
    for field in ["assets", "facets", "baseline"] {
        domain.swap = Some(field);
        assert!(keep(&live, &mut domain, true).is_err());
    }
    domain.swap = None;
    assert!(
        pollster::block_on(owner(domain.store).requests())
            .unwrap()
            .is_empty()
    );
    let ticket = keep(&live, &mut domain, true).unwrap().unwrap();
    let expected = live.clone();
    live.working.parts.clear();
    live.owned_facets.clear();
    live.assets.clear();
    live.showing.binding.generation += 1;
    drop(db);

    let mut log = Log::default();
    let id = {
        let mut db = DirectoryBackend::open(dir.path()).unwrap();
        pollster::block_on(owner(&mut db).complete(ticket, &mut log))
            .unwrap()
            .root
    };
    let mut db = DirectoryBackend::open(dir.path()).unwrap();
    let mut history = owner(&mut db);
    history.sealer = Arc::new(seal(13));
    assert!(pollster::block_on(history.historical(id)).is_err());
    let kept = pollster::block_on(owner(&mut db).historical(id)).unwrap();
    let read = |live: &Revision| {
        DocumentParts {
            revision: live,
            layout: &layout,
            metadata_dirty: false,
        }
        .historical(&kept)
    };
    let old = read(&live).unwrap();
    assert_eq!(old.source, expected.working);
    assert_eq!(old.baseline, expected.baseline);
    assert_eq!(old.owned_facets, expected.owned_facets);
    assert_eq!(old.assets, expected.assets);
    assert_eq!(old.context, graph);
    assert_eq!(old.source.parts["source"].bytes, native);
    if format == "mere.attributed-context/v1" {
        assert_eq!(
            Context::decode(&old.source.parts["source"].bytes).unwrap(),
            graph
        );
    }
    if let Some(id) = held {
        assert_eq!(kept.capture().dependencies["revision"], id);
    }
    live.showing.binding.document = Uuid::new_v4();
    assert!(read(&live).is_err());
}

#[test]
fn binary() {
    reopen("application/octet-stream")
}
#[test]
fn multipart() {
    reopen("text/html")
}
#[test]
fn graph_native() {
    reopen("mere.attributed-context/v1")
}
#[test]
fn vault_revision() {
    reopen("text/plain")
}
