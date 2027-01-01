use super::*;
use graphshell_host::coop::{self, GraphAuthority, GraphReading, Owner, control, network};
use personae::IdentityProvider;
use std::sync::Mutex as SyncMutex;

const TURNSTONE_APP: &str = "turnstone";

use crate::resident_mere_coop_identity::OwnerIdentity;

struct Attached(SharedHost);
impl GraphAuthority for Attached {
    fn read(&self) -> GraphReading {
        run(async {
            let host = self.0.lock().await;
            let session = host.graph_session();
            GraphReading {
                graph: session.graph().clone(),
                revision: Revision(session.journal().live_cursor().0),
                authors: session
                    .changes()
                    .iter()
                    .rev()
                    .take(32)
                    .rev()
                    .map(|c| c.author.clone())
                    .collect(),
            }
        })
    }
    fn transact(
        &self,
        expected: Revision,
        author: Author,
        deltas: Vec<kernel::graph::apply::GraphDelta>,
    ) -> Result<(), String> {
        run(async {
            self.0
                .lock()
                .await
                .transact_coop(expected, author, deltas)
                .await
                .map_err(|e| e.to_string())
        })
    }
}
struct Activity {
    owner: coop::SharedOwner<Protected<DirectoryBackend>>,
    identity: Arc<OwnerIdentity>,
    contact: coop::Card,
    ledger: Arc<std::sync::RwLock<notochord::RevocationLedger>>,
    _stop: tokio::sync::oneshot::Sender<()>,
    browsers: Vec<coop::browser::Bridge>,
}
#[derive(Default)]
pub(super) struct Activities(SyncMutex<HashMap<SessionId, Activity>>);
impl Activities {
    fn call(
        &self,
        shared: &Arc<MereShared>,
        request: control::Request,
    ) -> Result<control::Reply, String> {
        let graph = request.graph();
        let mut activities = self.0.lock().map_err(|_| "co-op activities lock")?;
        if activities
            .get(&graph)
            .is_some_and(|activity| !activity.identity.current())
        {
            activities.remove(&graph);
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = activities.entry(graph) {
            let manifest = run(shared.sessions().list())
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|m| m.session_id == graph)
                .ok_or("choose an existing graph in this mere")?;
            if manifest.trashed.is_some() || manifest.codicil_read_only {
                return Err("choose a live writable graph".into());
            }
            let custody = shared
                .coop_custody
                .as_ref()
                .ok_or("co-op custody is not composed")?;
            let identity = Arc::new(OwnerIdentity::bind(Arc::clone(custody), shared.coop_wallet.clone(), graph)?);
            let host = run(shared.host(graph))?;
            let mut owner = run(Owner::attach(
                shared.backend.clone(),
                graph,
                identity.master_public_key().to_bytes(),
                Arc::new(Attached(host)),
            ))?;
            let live_identity = identity.clone();
            let live_shared = Arc::downgrade(shared);
            owner.set_access_guard(Arc::new(move || {
                if !live_identity.current() || !live_identity.listed() {
                    return false;
                }
                let Some(shared) = live_shared.upgrade() else {
                    return false;
                };
                run(shared.sessions().list()).is_ok_and(|sessions| {
                    sessions.iter().any(|m| {
                        m.session_id == graph && m.trashed.is_none() && !m.codicil_read_only
                    })
                })
            }));
            let owner = Arc::new(SyncMutex::new(owner));
            let transport = run(network::bind_with_relays(
                &*identity,
                &shared.coop_relays,
                transport::BindIps::WILDCARD,
            ))?;
            let contact = run(network::card(&*identity, graph, &transport))?;
            let issuers = [identity.master_public_key().to_bytes(), identity.machine_key()?];
            let mut host = network::host_signed_by(owner.clone(), &issuers)?;
            let ledger = host.revocations().clone();
            let (stop, mut stopped) = tokio::sync::oneshot::channel();
            if !armillary::tasks::spawn_tracked(async move {
                loop {
                    let incoming = tokio::select! {_=&mut stopped=>break,incoming=host.accept_one(&*transport,coop::now_ms)=>incoming};
                    match incoming {
                        Ok(Ok(session)) => {
                            armillary::tasks::spawn_tracked(async move {
                                let _ = session.finished().await;
                            });
                        },
                        Ok(Err(_)) => {},
                        Err(_) => break,
                    }
                }
            }) {
                return Err("resident is stopping".into());
            }
            entry.insert(Activity {
                owner,
                identity,
                contact,
                ledger,
                _stop: stop,
                browsers: Vec::new(),
            });
        }
        let activity = activities.get_mut(&graph).unwrap();
        if !activity.identity.current() {
            return Err("identity locked; unlock before using co-op".into());
        }
        let manifest = run(shared.sessions().list())
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|m| m.session_id == graph)
            .ok_or("graph is no longer available")?;
        if manifest.trashed.is_some() || manifest.codicil_read_only {
            return Err("graph is no longer live and writable".into());
        }
        let invites = matches!(
            request,
            control::Request::InviteItems { .. } | control::Request::Invite { .. } | control::Request::Browser { editor: Some(_), .. }
        );
        if invites && !activity.identity.listed() {
            return Err("this machine is no longer on your list, so it can't invite".into());
        }
        let mut owner = activity.owner.lock().map_err(|_| "co-op owner lock")?;
        let mut issued=None;
        let mut chunk=None;
        let mut browser = None;
        activity.browsers.retain(coop::browser::Bridge::current);
        match request {
            control::Request::Read { .. } => {}
            control::Request::Browser { editor, .. } => {
                browser = Some(if let Some(editor) = editor {
                    let bridge = run(coop::browser::temporary(
                        activity.owner.clone(), graph, editor, coop::now_ms() + 24 * 60 * 60 * 1000,
                    ))?;
                    let secret = bridge.fragment.clone();
                    activity.browsers.push(bridge);
                    secret
                } else {
                    activity.browsers.clear();
                    owner.end_browsers();
                    String::new()
                })
            },
            control::Request::InviteItems {guest,items,revision,epoch,..}=>{
                let current=owner.owner_data();
                if revision!=current.revision||epoch!=current.epoch{return Err("Review the current items again.".into())}
                issued=Some(run(owner.invite_items(&*activity.identity,guest,items,coop::now_ms()+24*60*60*1000))?);
            }
            control::Request::SharedView{revision,epoch,change,..}=>{
                if epoch!=owner.owner_data().epoch{return Err("The session changed.".into())}
                run(owner.owner_view_change(chirograph::ProjectionSession("owner".into()),revision,change))?;
            }
            control::Request::Invite { guest, write, .. } => {
                issued=Some(run(owner.invite(
                    &*activity.identity,
                    guest,
                    write,
                    coop::now_ms() + 24 * 60 * 60 * 1000,
                ))?);
            },
            control::Request::Revoke { .. } => {
                let revoked = run(owner.revoke_only(&*activity.identity))?;
                activity
                    .ledger
                    .write()
                    .map_err(|_| "revocation lock")?
                    .fold(revoked.check().map_err(|e| format!("{e:?}"))?);
            },
            control::Request::Member { person, permissions, .. } => {
                if let Some(permissions) = permissions {
                    run(owner.set_permissions(&*activity.identity, person, permissions))?;
                } else if !owner.end_browser(person) {
                    let revoked = run(owner.revoke_guest(&*activity.identity, person))?;
                    activity.ledger.write().map_err(|_| "revocation lock")?
                        .fold(revoked.check().map_err(|e| format!("{e:?}"))?);
                }
            },
            control::Request::Parts(command) => run(owner.owner_parts(*command))?,
            control::Request::Chunk { request, .. } => chunk = Some(owner.owner_chunk(request)?),
            control::Request::Packet { .. } => return Err("unfinished part transfer".into()),
            control::Request::Edit(edit) => {
                run(owner.edit_owner(edit))?;
            },
        }
        Ok(control::Reply {
            data: owner.owner_data(),
            contact: activity.contact.clone(),
            invitation: issued.or_else(|| owner.invitation().cloned()),
            chunk,
            browser,
        })
    }
}

pub(super) fn register(
    catalog: &mut graphshell_host::endpoint_catalog::ResidentEndpointCatalog,
    shared: Arc<MereShared>,
    grants: AppRouteGrants,
) -> Result<(), graphshell_host::endpoint_catalog::ResidentEndpointCatalogError> {
    let route = format!("coop/{}", shared.route_key);
    let route_id = route.clone();
    catalog.register(&route, "Graph co-op owner controls", move |context| {
        let app = match context.application() {
            Some(app @ (graphshell_door::declaration::APP | TURNSTONE_APP)) => AppId::new(app),
            _ => return Err("co-op controls require an admitted local owner application".into()),
        };
        let shared = shared.clone();
        let grants = grants.clone();
        let route_id = route_id.clone();
        let domain = shared.route_key.clone();
        let access = shared.home_access.clone();
        let custody = shared.custody.clone();
        let authorize = Arc::new(move || {
            access.check(app.as_str())?;
            custody.writable()?;
            let policy = grants.current();
            for route in [mere_route_id(&domain), route_id.clone()] {
                policy
                    .permits(&app, &AppRouteId::new(route).map_err(|e| e.to_string())?)
                    .map_err(|_| "owner application access ended".to_string())?;
            }
            Ok(())
        });
        authorize()?;
        Ok(control::Endpoint::new(
            context.session().clone(),
            authorize,
            Arc::new(move |request| shared.coop.call(&shared, request)),
        ))
    })
}
