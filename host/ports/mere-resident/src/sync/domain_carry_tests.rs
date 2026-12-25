use super::*;

const CARRIED: &str = "practice-carried";

struct Owner {
    resident: ResidentReservoir,
    record: MereRecord,
    routes: MereRoutes,
    catalog: AppEndpointCatalog,
}

type Synced = (Arc<PersonalSyncHost>, ResidentBlobCustody, u8);

async fn owner(root: &Path, synced: Option<Synced>) -> Owner {
    let (resident, record, catalog, grants) = opened(root, CARRIED, None).await;
    let person = crate::resident_mere::fixture::retained_persona();
    let checked = Authority::graph(Arc::new(|_, graph| read(graph).map(drop)));
    let owned = DomainRegistration::new(CARRIED, AppId::new("woodshed"), "v1", checked)
        .with_causal_history();
    let mut routes = MereRoutes::new(root.to_path_buf(), person, catalog.clone(), grants)
        .with_registry(&DomainRegistry::new().register(owned).unwrap())
        .unwrap()
        .as_guest(CARRIED);
    if let Some((host, blobs, seed)) = synced {
        routes = routes
            .with_domain_transport(Some(host), signer(seed))
            .with_domain_blobs(blobs);
    }
    routes.load_access(&resident).await.unwrap();
    routes.serve(&record).await.unwrap();
    Owner {
        resident,
        record,
        routes,
        catalog,
    }
}

impl Owner {
    async fn door(&self) -> Client {
        let context = crate::resident_mere::fixture::context("woodshed");
        let route = format!("mere/{CARRIED}");
        let session = self
            .catalog
            .update(|catalog| catalog.open(&route, &context))
            .await
            .unwrap();
        DomainClient::over(session, CARRIED, "woodshed".into())
    }

    async fn close(self) {
        self.routes.close_domains().await.unwrap();
        drop(self.resident);
    }
}

pub(crate) async fn exercise_carry(
    dir: &Path,
    [near, far]: [Arc<PersonalSyncHost>; 2],
    [near_blobs, far_blobs]: [ResidentBlobCustody; 2],
) {
    let root = dir.join("carried-0");
    let plain = owner(&root, None).await;
    let mut client = plain.door().await;
    change(&mut client, &[("written", "before sync")]).await;
    let ids = |sessions: Vec<crate::domain_client::Session>| {
        let ids = sessions.into_iter().map(|held| (held.id, held.trashed));
        ids.collect::<BTreeMap<_, _>>()
    };
    let (extra, ()) = client.begin("Extra", |_| Ok(())).await.unwrap();
    client.trash(extra).await.unwrap();
    let before = ids(client.listed().await.unwrap());
    assert!(before[&extra]);
    drop(client);
    plain.close().await;

    let wanted = Some(kept(&[("written", "before sync")]));
    for _ in 0..2 {
        let here = owner(&root, Some((near.clone(), near_blobs.clone(), 0xc2))).await;
        here.routes.serve(&here.record).await.unwrap();
        let mut client = here.door().await;
        assert_eq!(ids(client.listed().await.unwrap()), before);
        assert_eq!(together(&client.lines().await.unwrap()).unwrap(), wanted);
        drop(client);
        here.close().await;
    }

    let here = owner(&root, Some((near, near_blobs, 0xc2))).await;
    let there = owner(&dir.join("carried-1"), Some((far, far_blobs, 0xc3))).await;
    let mut client = there.door().await;
    until(
        &mut client,
        "what was written before sync arrives",
        |lines| together(lines).unwrap() == wanted,
    )
    .await;
    drop(client);
    here.close().await;
    there.close().await;
}
