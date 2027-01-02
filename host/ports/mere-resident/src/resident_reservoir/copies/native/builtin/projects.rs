//! Preserve repository coordinates and pinned dependency content. No checkout,
//! filesystem read, branch ancestry, live buffer, or authority is inherited.
use super::*;
use mere_projects::{Content, PrivateDraft};

use catchment::MereBlobRef;
use mere_projects::{ProjectReference, Projects, Record, Revision};

fn items(all: &Projects) -> Vec<Item> {
    all.references
        .iter()
        .map(|(rev, p)| Item {
            key: rev.to_string(),
            title: format!("{} · {}", title(&p.name), &rev.to_string()[..12]),
        })
        .collect()
}

fn state(all: &Projects) -> Result<String, String> {
    fingerprint(&(
        all.references.keys().collect::<Vec<_>>(),
        all.drafts.keys().collect::<Vec<_>>(),
    ))
}

async fn verified(h: &mut Histories<'_>, body: &MereBlobRef) -> Result<Vec<u8>, String> {
    if body.mere != h.from.id {
        return Err("A project body belongs to another Mere.".into());
    }
    let bytes = h.source.as_mut().ok_or(STALE)?.read_body(body).await?;
    if bytes.len() as u64 != body.bytes || blake3::hash(&bytes).as_bytes() != &body.content {
        return Err("A project body failed verification.".into());
    }
    Ok(bytes)
}

async fn stage(
    h: &mut Histories<'_>,
    body: &mut MereBlobRef,
    check: &impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let bytes = verified(h, body).await?;
    check()?;
    let client = h.dest.as_mut().ok_or(STALE)?;
    let copy = client.store_body(&bytes).await?;
    if copy.mere != h.to.id
        || copy.content != body.content
        || copy.bytes != body.bytes
        || client.read_body(&copy).await? != bytes
    {
        return Err("A project body was not confirmed in the destination.".into());
    }
    *body = copy;
    Ok(())
}

pub(super) async fn answer(
    h: &mut Histories<'_>,
    task: Task,
    check: impl Fn() -> Result<(), String>,
) -> Result<Answer, String> {
    let source = mere_projects::read(&one(&mut h.source).await?)?;
    let catalog = items(&source);
    if matches!(task, Task::Catalog) {
        return Ok(Answer::Catalog(catalog));
    }
    let (key, selected) = request(&task);
    let item = catalog.into_iter().find(|i| i.key == key).ok_or(STALE)?;
    let rev = Revision::try_from(key.to_string())?;
    let mut project = source.references[&rev].clone();
    if project.revision()? != rev {
        return Err(STALE.into());
    }
    let mut required = vec![
        scope_label(&project),
        "Only captured records. Checkouts, grants and edit histories stay in place.".into(),
    ];
    for (name, d) in &project.dependencies {
        required.push(format!(
            "{} · {} {} from {} · {} · {}",
            title(name),
            title(&d.item),
            title(&d.version),
            title(&d.source),
            title(&d.role),
            d.body
                .as_ref()
                .map_or_else(|| "reference".into(), |b| format!("{} bytes", b.bytes))
        ));
        if let Some(body) = &d.body {
            verified(h, body).await?;
        }
    }
    let mut optional = Vec::new();
    let mut drafts = Vec::new();
    for (&id, draft) in &source.drafts {
        if draft.reference != rev {
            continue;
        }
        let key = id.to_string();
        let label = format!(
            "Draft {} · {} · {} files",
            &key[..12],
            i64::try_from(draft.captured_at_ms)
                .ok()
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map_or_else(
                    || format!("{} ms since epoch", draft.captured_at_ms),
                    |d| d.to_rfc3339()
                ),
            draft.changes.len()
        );
        if !draft.unread.is_empty() {
            required.push(format!(
                "Unavailable: {label} ({} unread paths)",
                draft.unread.len()
            ));
            continue;
        }
        let buffers = draft
            .changes
            .values()
            .map(|c| c.buffers.len())
            .sum::<usize>();
        optional.push(Item {
            key: key.clone(),
            title: format!(
                "{label} · staged and disk changes, {buffers} unsaved buffer{}",
                if buffers == 1 { "" } else { "s" }
            ),
        });
        if selected.contains(&key) {
            required.push(format!(
                "{label} · {}",
                draft.base.as_ref().map_or_else(
                    || "no base commit".into(),
                    |b| format!(
                        "base {}{}",
                        b.commit,
                        b.subtree
                            .as_ref()
                            .map_or_else(String::new, |s| format!(", subtree {s}"))
                    )
                )
            ));
            for (path, change) in &draft.changes {
                required.push(format!(
                    "{path}: base {}, staged {}, disk {}{}",
                    describe(&change.base),
                    describe(&change.staged),
                    describe(&change.disk),
                    change
                        .moved_from
                        .as_ref()
                        .map_or_else(String::new, |p| format!(", moved from {p}"))
                ));
                for (editor, buffer) in &change.buffers {
                    required.push(format!(
                        "Unsaved in {} · {} bytes · opened on {}",
                        title(editor),
                        buffer.text.body.bytes,
                        describe(&buffer.opened)
                    ));
                }
                for file in change.files() {
                    verified(h, &file.body).await?;
                }
            }
            drafts.push((id, draft.clone()));
        }
    }
    if drafts.len() != selected.len() {
        return Err("Incomplete or missing captured draft.".into());
    }
    let dest = mere_projects::read(&one(&mut h.dest).await?)?;
    let plan = Plan {
        item,
        version: fingerprint(&(rev, selected))?,
        destination: state(&dest)?,
        required,
        optional,
        selected: selected.to_vec(),
        source_node: Some(mere_projects::address::<ProjectReference>(rev)),
    };
    let Task::Install(ref approved) = task else {
        return Ok(Answer::Plan(plan));
    };
    if *approved != plan {
        return Err(STALE.into());
    }
    project.project = Uuid::new_v4();
    project.follows.clear();
    project.forked_from = None;
    check()?;
    h.writer().await?;
    for dep in project.dependencies.values_mut() {
        if let Some(body) = &mut dep.body {
            stage(h, body, &check).await?;
        }
    }
    let address = project.revision()?;
    for (_, copy) in &mut drafts {
        copy.project = project.project;
        copy.reference = address;
        copy.draft = Uuid::new_v4();
        copy.device = "Reviewed import".to_owned();
        copy.follows.clear();
        stage_draft(h, copy, &check).await?;
    }
    let current = mere_projects::read(&one(&mut h.source).await?)?;
    if current.references.get(&rev) != source.references.get(&rev)
        || drafts
            .iter()
            .any(|(id, _)| current.drafts.get(id) != source.drafts.get(id))
    {
        return Err(STALE.into());
    }
    check()?;
    h.writer()
        .await?
        .edit("Projects", |graph| {
            check()?;
            let held = mere_projects::read(graph)?;
            if state(&held)? != plan.destination
                || held
                    .references
                    .values()
                    .any(|p| p.project == project.project)
            {
                return Err(STALE.into());
            }
            let who = graph.write_author().asserter_iri();
            if mere_projects::save_reference(graph, &who, &project)? != address {
                return Err(STALE.into());
            }
            for (_, draft) in &drafts {
                mere_projects::save_draft(graph, &who, draft)?;
            }
            mere_projects::validate(graph)
        })
        .await?;
    let installed = mere_projects::read(&one(&mut h.dest).await?)?;
    if installed.references.get(&address) != Some(&project) {
        return Err(
            "Project write not confirmed. Inspect the destination before repeating.".into(),
        );
    }
    for (_, draft) in &drafts {
        if installed.drafts.get(&draft.revision()?) != Some(draft) {
            return Err("Draft not confirmed. Inspect the destination before repeating.".into());
        }
    }
    Ok(Answer::Installed(Confirmed {
        key: address.to_string(),
        node: Some(mere_projects::address::<ProjectReference>(address)),
    }))
}

fn scope_label(reference: &ProjectReference) -> String {
    use mere_projects::{Members, RelPath};
    let paths = |set: &BTreeSet<RelPath>| {
        set.iter()
            .map(RelPath::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut details = vec![reference.repository.as_ref().map_or_else(
        || "Unbound project".into(),
        |git| {
            format!(
                "Git roots: {}",
                git.roots.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        },
    )];
    let scope = &reference.scope;
    let root = scope
        .root
        .as_ref()
        .map_or("repository root", RelPath::as_str);
    details.push(match &scope.members {
        Members::WholeRoot => format!("Scope: all under {root}"),
        Members::Listed(set) => format!("Scope: {} under {root}", paths(set)),
    });
    if !scope.exclude.is_empty() {
        details.push(format!("Excluded: {}", paths(&scope.exclude)));
    }
    if !scope.private_names.is_empty() {
        details.push(format!(
            "Private unless named: {}",
            scope
                .private_names
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    details.join(" · ")
}

fn describe(version: &Content) -> String {
    version.file().map_or_else(
        || "absent".into(),
        |f| format!("{} bytes ({})", f.body.bytes, &f.blob[..12]),
    )
}

async fn stage_draft(
    h: &mut Histories<'_>,
    draft: &mut PrivateDraft,
    check: &impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    for c in draft.changes.values_mut() {
        for content in [&mut c.base, &mut c.staged, &mut c.disk]
            .into_iter()
            .chain(c.buffers.values_mut().map(|b| &mut b.opened))
        {
            if let Content::File(f) = content {
                stage(h, &mut f.body, check).await?;
            }
        }
        for buffer in c.buffers.values_mut() {
            stage(h, &mut buffer.text.body, check).await?;
        }
    }
    Ok(())
}
