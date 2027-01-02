//! Exercise the actual media door and independent local destination with
//! the synced pair's working capture, including a large body and an editor.
use super::*;
use crate::resident_reservoir::copies::Desk;

pub(super) async fn copy_capture(
    routes: &MereRoutes,
    resident: &ResidentReservoir,
    source: &ProjectReference,
    draft: &PrivateDraft,
) {
    // A second reference has a required body plus a deliberately partial
    // capture. Its reference is copyable, the unread draft is not.
    let original = resident
        .meres()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.domain.as_str() == mere_projects::DOMAIN)
        .unwrap();
    let mut fixture = ProjectsClient::over(
        routes
            .import_client(&original, true)
            .await
            .unwrap()
            .unwrap(),
    );
    let mut pinned = source.clone();
    pinned.project = Uuid::new_v4();
    pinned.name = "Pinned reference".into();
    let pin = draft.changes[&path("src/tile.bin")]
        .disk
        .file()
        .unwrap()
        .body
        .clone();
    pinned.dependencies.insert(
        "tile".into(),
        mere_projects::Dependency {
            source: "asset catalog".into(),
            item: "tile.bin".into(),
            role: "map tile".into(),
            version: "v1".into(),
            body: Some(pin.clone()),
        },
    );
    let reference = fixture.save_reference(&pinned).await.unwrap();
    let mut partial = draft.clone();
    partial.project = pinned.project;
    partial.reference = reference;
    partial.draft = Uuid::new_v4();
    partial
        .unread
        .insert("private_path".into(), "not readable".into());
    fixture.save_draft(&partial).await.unwrap();
    drop(fixture);
    let home = resident
        .create_home("Copy library".into(), catchment::HomeAccess::default())
        .await
        .unwrap();
    let record = resident
        .ensure_in(
            routes,
            &AppId::new("woodshed"),
            home.id,
            DomainId::new("projects").unwrap(),
        )
        .await
        .unwrap();
    let mut desk = Desk::default();
    macro_rules! click {
        ($menu:expr,$action:expr) => {{
            let i = $menu
                .actions
                .iter()
                .position(|a| a.contains($action))
                .unwrap_or_else(|| {
                    panic!("missing {} in {:?}: {}", $action, $menu.actions, $menu.text)
                });
            Box::pin(desk.respond(resident, routes, Some(($menu.token, i))))
                .await
                .unwrap()
        }};
    }
    for saved in [false, true] {
        let start = Box::pin(desk.respond(resident, routes, None))
            .await
            .unwrap();
        let items = click!(start, "Private projects → Copy library");
        let plain = click!(items, "Notes");
        assert!(!plain.text.contains("src/other.rs"));
        let review = click!(plain, "Include · Draft");
        assert!(
            review.text.contains("src/other.rs")
                && review.text.contains("knot")
                && review.text.contains("staged")
                && review.text.contains("disk")
        );
        // The reviewed exclusion rules mention .env. Its contents and
        // the file itself must never be offered or installed.
        assert!(!review.text.contains("TOKEN=private"));
        assert!(!review.text.contains(".env: base "));
        assert_eq!(review.text.contains("Already copied"), saved);
        if !saved {
            assert!(
                routes
                    .import_client(&record, false)
                    .await
                    .unwrap()
                    .is_none()
            );
            let approved = click!(review, "Approve selected");
            let installed = click!(approved, "Make independent copy");
            assert!(
                installed.text.contains("Private receipt saved"),
                "{}",
                installed.text
            );
        }
    }
    let start = Box::pin(desk.respond(resident, routes, None))
        .await
        .unwrap();
    let items = click!(start, "Private projects → Copy library");
    let preview = click!(items, "Pinned reference");
    assert!(preview.text.contains("tile.bin") && preview.text.contains("unread paths"));
    assert!(!preview.text.contains("private_path"));
    assert!(
        !preview
            .actions
            .iter()
            .any(|line| line.contains("Include · Draft"))
    );
    let approved = click!(preview, "Approve selected");
    let done = click!(approved, "Make independent copy");
    assert!(done.text.contains("Private receipt saved"), "{}", done.text);
    let mut dest = routes.import_client(&record, false).await.unwrap().unwrap();
    dest.refresh().await.unwrap();
    let installed = mere_projects::read(&dest.graph().unwrap()).unwrap();
    assert_eq!((installed.references.len(), installed.drafts.len()), (2, 1));
    let pins = installed
        .references
        .values()
        .find(|p| p.name == pinned.name)
        .unwrap();
    let body = pins.dependencies["tile"].body.as_ref().unwrap();
    assert_eq!(body.mere, record.id);
    assert_ne!(body.mere, pin.mere);
    assert_eq!(body.content, pin.content);
    assert_eq!(dest.read_body(body).await.unwrap(), tile());
    let (version, copy) = installed
        .references
        .iter()
        .find(|(_, p)| p.name == source.name)
        .unwrap();
    assert_ne!(source.project, copy.project);
    assert!(copy.forked_from.is_none() && copy.follows.is_empty());
    assert_eq!(copy.repository, source.repository);
    let (_, new) = installed.drafts.first_key_value().unwrap();
    assert_ne!(new.draft, draft.draft);
    assert_eq!(new.reference, *version);
    assert_eq!(new.project, copy.project);
    assert!(new.follows.is_empty());
    assert_eq!(
        new.changes.keys().collect::<Vec<_>>(),
        draft.changes.keys().collect::<Vec<_>>()
    );
    assert!(!new.changes.contains_key(&path(".env")));
    for (name, change) in &new.changes {
        let old = &draft.changes[name];
        assert_eq!(change.files().count(), old.files().count());
        for (before, after) in old.files().zip(change.files()) {
            assert_ne!(before.body.mere, after.body.mere);
            assert_eq!(after.body.mere, record.id);
            assert_eq!(after.body.content, before.body.content);
            let bytes = dest.read_body(&after.body).await.unwrap();
            assert_eq!(blake3::hash(&bytes).as_bytes(), &before.body.content);
        }
    }
}
