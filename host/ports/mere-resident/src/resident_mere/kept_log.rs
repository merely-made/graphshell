use super::*;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use chirograph::{
    CachePolicy, CarrierFailure, PresentationManifest, ResourceChunkRequest, ResourceChunkResponse,
};
use graphshell_door::log_door::{
    LOG_BUSY, LOG_CALL_INTENT, LogAnswer, LogCall, LogOp, LogReply, MAX_BATCH_BYTES, MAX_KEYS,
    MAX_PART_BYTES, decode_writes, frame,
};
use graphshell_host::endpoint_catalog::{ResidentEndpoint, ResidentEndpointCatalog};
use muniment::Backend as _;

const SESSION: &str = "mere.kept-log/v1";
const FILE: &str = "log.redb";
const IDLE_TURN: Duration = Duration::from_secs(60);
const ANSWERS: usize = 2;

struct Turn {
    session: u64,
    active: Instant,
}

struct State {
    generation: u64,
    turn: Option<Turn>,
}

pub(super) struct KeptLog {
    home_access: crate::resident_reservoir::homes::Access,
    domain: String,
    owner: AppId,
    backend: Protected<RedbBackend>,
    gate: Arc<dyn pandect::RetainedCustody>,
    state: std::sync::Mutex<State>,
    sessions: AtomicU64,
}

fn poisoned<T>(_: T) -> String {
    "the history's state is poisoned".into()
}

impl KeptLog {
    pub(super) fn available(&self) -> bool {
        self.gate.writable().is_ok()
    }

    pub(super) fn owner(&self) -> &str {
        self.owner.as_str()
    }

    fn enter(&self, session: u64) -> Result<(), String> {
        let mut state = self.state.lock().map_err(poisoned)?;
        match &state.turn {
            Some(turn) if turn.session != session && turn.active.elapsed() < IDLE_TURN => {
                Err(LOG_BUSY.into())
            },
            _ => {
                state.turn = Some(Turn {
                    session,
                    active: Instant::now(),
                });
                Ok(())
            },
        }
    }

    fn hold(&self, session: u64) -> Result<(), String> {
        let mut state = self.state.lock().map_err(poisoned)?;
        match &mut state.turn {
            Some(turn) if turn.session == session => {
                turn.active = Instant::now();
                Ok(())
            },
            _ => Err("a change needs its turn first".into()),
        }
    }

    fn touch(&self, session: u64) -> Result<(), String> {
        if let Some(turn) = &mut self.state.lock().map_err(poisoned)?.turn
            && turn.session == session
        {
            turn.active = Instant::now();
        }
        Ok(())
    }

    fn leave(&self, session: u64) {
        if let Ok(mut state) = self.state.lock()
            && state
                .turn
                .as_ref()
                .is_some_and(|turn| turn.session == session)
        {
            state.turn = None;
        }
    }

    fn generation(&self) -> Result<u64, String> {
        Ok(self.state.lock().map_err(poisoned)?.generation)
    }

    async fn apply(&self, session: u64, writes: &[muniment::WriteOp]) -> Result<(), String> {
        self.hold(session)?;
        stickleback::check_kept_writes(&self.backend, writes)
            .await
            .map_err(|error| error.to_string())?;
        self.hold(session)?;
        self.backend
            .apply(writes)
            .await
            .map_err(|error| error.to_string())?;
        self.state.lock().map_err(poisoned)?.generation += 1;
        Ok(())
    }
}

struct LogEndpoint {
    log: Arc<KeptLog>,
    grants: AppRouteGrants,
    request: AppRequest,
    session: u64,
    staged: Vec<u8>,
    answers: VecDeque<ResourceResponse>,
}

impl Drop for LogEndpoint {
    fn drop(&mut self) {
        self.log.leave(self.session);
    }
}

impl LogEndpoint {
    fn open(
        log: Arc<KeptLog>,
        context: &AdmittedEndpointContext,
        grants: AppRouteGrants,
        route: &str,
    ) -> Result<Self, String> {
        let app = context
            .application()
            .ok_or("this history needs an admitted application")?;
        if app != log.owner.as_str() {
            return Err(format!("{} is kept by {}", log.domain, log.owner.as_str()));
        }
        let endpoint = Self {
            session: log.sessions.fetch_add(1, Ordering::Relaxed),
            log,
            grants,
            request: AppRequest::new(
                AppId::new(app),
                AppRouteId::new(route).map_err(|error| error.to_string())?,
            ),
            staged: Vec::new(),
            answers: VecDeque::new(),
        };
        endpoint.check()?;
        Ok(endpoint)
    }

    fn check(&self) -> Result<(), String> {
        self.log.gate.writable()?;
        self.log.home_access.check(self.request.app.as_str())?;
        self.grants
            .current()
            .permits(&self.request.app, &self.request.route)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn named(session: &ProjectionSession) -> Result<(), String> {
        match session.0 == SESSION {
            true => Ok(()),
            false => Err("this history has one session".into()),
        }
    }

    fn part(&mut self, offset: u64, bytes: &[u8]) -> Result<(), String> {
        self.log.hold(self.session)?;
        if offset == 0 {
            self.staged.clear();
        }
        if bytes.len() > MAX_PART_BYTES || offset != self.staged.len() as u64 {
            return Err("a part of the change is out of place".into());
        }
        if offset + bytes.len() as u64 > MAX_BATCH_BYTES {
            return Err(format!(
                "one change may hold at most {MAX_BATCH_BYTES} bytes"
            ));
        }
        self.staged.extend_from_slice(bytes);
        Ok(())
    }

    fn exec(&mut self, op: LogOp) -> Result<(LogAnswer, Vec<u8>), String> {
        let done = Ok((LogAnswer::Done, Vec::new()));
        let failed = |error: muniment::StoreError| error.to_string();
        match op {
            LogOp::State => done,
            LogOp::Enter => {
                self.log.enter(self.session)?;
                done
            },
            LogOp::Leave => {
                self.staged = Vec::new();
                self.log.leave(self.session);
                done
            },
            LogOp::Get { keys } => {
                if keys.len() > MAX_KEYS {
                    return Err(format!("one read may name at most {MAX_KEYS} keys"));
                }
                let values = run(self.log.backend.get_many(&keys)).map_err(failed)?;
                let lengths = values
                    .iter()
                    .map(|value| value.as_ref().map(|value| value.len() as u64))
                    .collect();
                Ok((
                    LogAnswer::Values { lengths },
                    values.into_iter().flatten().flatten().collect(),
                ))
            },
            LogOp::List { prefix } => {
                let keys = run(self.log.backend.list(&prefix)).map_err(failed)?;
                Ok((LogAnswer::Keys { keys }, Vec::new()))
            },
            LogOp::Scan { start, end } => {
                let keys = run(self.log.backend.scan(&start, &end)).map_err(failed)?;
                Ok((LogAnswer::Keys { keys }, Vec::new()))
            },
            LogOp::Part { offset, bytes } => {
                self.part(offset, &bytes)?;
                done
            },
            LogOp::Apply { len, hash } => {
                let batch = std::mem::take(&mut self.staged);
                if batch.len() as u64 != len || ContentHash::of(&batch).to_string() != hash {
                    return Err("the change did not arrive whole".into());
                }
                let writes = decode_writes(&batch)?;
                run(self.log.apply(self.session, &writes))?;
                done
            },
        }
    }

    fn answer(&mut self, payload: &[u8]) -> Result<(), String> {
        let call: LogCall = chirograph::wire::decode(payload)
            .map_err(|error| format!("the call is malformed: {error}"))?;
        self.log.touch(self.session)?;
        let (answer, values) = self.exec(call.op)?;
        let reply = LogReply {
            generation: self.log.generation()?,
            answer,
        };
        while self.answers.len() >= ANSWERS {
            self.answers.pop_front();
        }
        self.answers.push_back(ResourceResponse {
            session: ProjectionSession(SESSION.into()),
            resource: ContentHash::of(payload),
            bytes: frame(&reply, &[&values])?,
        });
        Ok(())
    }

    fn held(
        &self,
        session: &ProjectionSession,
        resource: ContentHash,
    ) -> Result<&ResourceResponse, String> {
        Self::named(session)?;
        self.answers
            .iter()
            .find(|answer| answer.resource == resource)
            .ok_or_else(|| "that answer is no longer held".to_string())
    }

    fn request() -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: ProjectionSession(SESSION.into()),
            score: Score::new(Arrangement::Spiral(Default::default())),
        }
    }
}

impl ResidentEndpoint for LogEndpoint {
    fn is_live(&self) -> bool {
        self.check().is_ok()
    }

    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: format!("Kept history: {}", self.log.domain),
            projections: vec![ProjectionOffer {
                label: self.log.domain.clone(),
                request: Self::request(),
            }],
        }
    }

    fn snapshot(
        &mut self,
        request: ProjectionRequest,
    ) -> Result<ProjectionSnapshot, CarrierFailure> {
        crate::resident_projection::check_card_version(request.version)?;
        self.check()?;
        Self::named(&request.session)?;
        Ok(ProjectionSnapshot {
            version: request.version,
            session: request.session,
            scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), Scene::new())
                .map_err(|error| format!("{error:?}"))?,
            presentation: PresentationManifest::default(),
            cache_policy: CachePolicy::default(),
        })
    }

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, CarrierFailure> {
        self.check()?;
        Ok(self.held(&request.session, request.resource)?.clone())
    }

    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, CarrierFailure> {
        self.check()?;
        let whole = self.held(&request.session, request.resource)?;
        Ok(ResourceChunkResponse::slice(
            whole,
            request.offset,
            request.length,
        ))
    }

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, CarrierFailure> {
        self.check()?;
        Self::named(&intent.session)?;
        if intent.intent != LOG_CALL_INTENT {
            return Ok(IntentResult::Rejected {
                reason: format!("this history has one intent, {LOG_CALL_INTENT}"),
            });
        }
        Ok(match self.answer(&intent.payload) {
            Ok(()) => IntentResult::Accepted,
            Err(reason) => IntentResult::Rejected { reason },
        })
    }
}

impl MereRoutes {
    pub(super) async fn serve_log(
        &self,
        record: &MereRecord,
        keys: &ReservoirCustody,
        owner: AppId,
    ) -> Result<ResidentEndpointRoute, String> {
        let domain = record.domain.as_str();
        let route_key = record.route_key();
        let route = ResidentEndpointRoute::new(mere_route_id(&route_key), MERE_NOTICE_POLL)
            .map_err(|error| error.to_string())?;
        let mut served = self.inner.logs.lock().await;
        if served.contains_key(&route_key) {
            return Ok(route);
        }
        let seal = (keys.for_lane)(format!("mere.reservoir/{}/log/v1", record.id));
        seal.gate.writable()?;
        let catalog = self
            .inner
            .catalog
            .upgrade()
            .ok_or("the application catalog is closed")?;
        let dir = catchment::mere_dir(&self.inner.shared_root, self.persona(), record.id);
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let raw = RedbBackend::open(dir.join(FILE)).map_err(|error| error.to_string())?;
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |since| since.as_micros() as u64);
        let log = Arc::new(KeptLog {
            home_access: self.homes()?.guard(record)?,
            domain: domain.into(),
            owner,
            gate: seal.gate.clone(),
            backend: seal.protect(raw),
            state: std::sync::Mutex::new(State {
                generation: started,
                turn: None,
            }),
            sessions: AtomicU64::new(1),
        });
        let (opened, grants, id) = (
            log.clone(),
            self.inner.grants.clone(),
            route.id().to_string(),
        );
        catalog
            .update(|catalog: &mut ResidentEndpointCatalog| {
                catalog.register_erased(route.id(), format!("Mere: {domain}"), move |context| {
                    LogEndpoint::open(opened.clone(), context, grants.clone(), &id)
                        .map(|endpoint| Box::new(endpoint) as Box<dyn ResidentEndpoint>)
                })
            })
            .await
            .map_err(|error| error.to_string())?;
        self.inner.grants.grant_default(route.clone());
        for ((id, app), access) in self.inner.access.lock().await.iter() {
            if *id == record.id {
                self.publish_access(&route_key, app, access);
            }
        }
        served.insert(route_key, log);
        Ok(route)
    }
}
