use std::time::Duration;

use super::*;
use crate::mod_loader::InstallRecord;

pub(crate) const DEFAULT_MAX_FETCHES_PER_TURN: u32 = 32;

pub(crate) const DEFAULT_FETCH_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug)]
pub struct Quota {
    pub mem_bytes: usize,
    pub epoch_deadline_ticks: u64,
    pub max_fetches_per_turn: u32,
    pub fetch_wait: Duration,
    pub fuel: u64,
}

impl Default for Quota {
    fn default() -> Self {
        Self {
            mem_bytes: 64 * 1024 * 1024,
            epoch_deadline_ticks: 200,
            max_fetches_per_turn: DEFAULT_MAX_FETCHES_PER_TURN,
            fetch_wait: DEFAULT_FETCH_WAIT,
            fuel: Budget::interactive().fuel,
        }
    }
}

impl From<Quota> for Budget {
    fn from(quota: Quota) -> Self {
        Self {
            mem_bytes: quota.mem_bytes,
            epoch_deadline_ticks: quota.epoch_deadline_ticks,
            fuel: quota.fuel,
            ..Self::interactive()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnOutcome {
    Applied(u64),
    Conflict(u64),
    UnknownNode(u64),
    Refused(String),
    PageMoved,
}

pub(crate) fn guarded<'a, R, F>(
    store: &'a mut GuestStore<ScriptHost>,
    call: impl FnOnce(&'a mut wasmtime::Store<Guest<ScriptHost>>) -> F,
) -> wasmtime::Result<R>
where
    F: std::future::Future<Output = wasmtime::Result<R>> + 'a,
{
    let _watchdog = guest_sandbox::watchdog(store.engine());
    store.run(call)
}

pub(crate) async fn turn(
    bindings: &DocumentCore,
    store: &mut wasmtime::Store<Guest<ScriptHost>>,
    ev: Event,
) -> wasmtime::Result<Result<ApplyBatch, TurnError>> {
    store
        .run_concurrent(async |accessor| bindings.call_handle_event(accessor, ev).await)
        .await?
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReloadError {
    Check(CheckReport),
    Refused(String),
    Instantiate(String),
    Activate(String),
}

impl ReloadError {
    pub fn words(&self) -> String {
        match self {
            Self::Check(report) => report.words(),
            Self::Refused(why) => why.clone(),
            Self::Instantiate(why) => format!("instantiate: {why}"),
            Self::Activate(why) => format!("activate: {why}"),
        }
    }
}

impl std::fmt::Display for ReloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words())
    }
}

impl std::error::Error for ReloadError {}

pub struct DocumentScript {
    store: GuestStore<ScriptHost>,
    bindings: DocumentCore,
}

impl DocumentScript {
    pub fn attach(
        component_path: &Path,
        dom: ScriptedDom,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
    ) -> wasmtime::Result<Self> {
        Self::attach_with(component_path, None, dom, grant, quota, fetcher, net_origins)
    }

    pub fn attach_pinned(
        component_path: &Path,
        record: &InstallRecord,
        dom: ScriptedDom,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
    ) -> wasmtime::Result<Self> {
        Self::attach_with(
            component_path,
            Some(record),
            dom,
            grant,
            quota,
            fetcher,
            net_origins,
        )
    }

    fn instantiate(
        component_path: &Path,
        pin: Option<&InstallRecord>,
        dom: ScriptedDom,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
    ) -> wasmtime::Result<(GuestStore<ScriptHost>, DocumentCore)> {
        let engine = guarded_engine()?;
        let (mut store, bindings) =
            build_instance(&engine, component_path, dom, grant, quota.into(), pin)?;
        store.data_mut().fetcher = fetcher;
        store.data_mut().net_origins = net_origins;
        store.data_mut().max_fetches_per_turn = quota.max_fetches_per_turn;
        store.data_mut().fetch_wait = quota.fetch_wait;
        store.data_mut().waits = store.waits();
        Ok((store, bindings))
    }

    fn attach_with(
        component_path: &Path,
        pin: Option<&InstallRecord>,
        dom: ScriptedDom,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
    ) -> wasmtime::Result<Self> {
        let (mut store, bindings) =
            Self::instantiate(component_path, pin, dom, grant, quota, fetcher, net_origins)?;
        Self::activate(&mut store, &bindings)?;
        Ok(Self { store, bindings })
    }

    fn activate(
        store: &mut GuestStore<ScriptHost>,
        bindings: &DocumentCore,
    ) -> wasmtime::Result<()> {
        guarded(store, |store| bindings.call_activate(store))
    }

    pub fn reload(
        &mut self,
        component_path: &Path,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
        mut record: Option<&mut InstallRecord>,
    ) -> Result<(), ReloadError> {
        let fail = |record: &mut Option<&mut InstallRecord>, e: ReloadError| {
            if let Some(r) = record.as_deref_mut() {
                match &e {
                    ReloadError::Check(report) => r.note_check(report.words()),
                    other => r.note_trap(format!("reload: {}", other.words())),
                }
            }
            e
        };
        let report = crate::check(component_path, grant, &World::document_core())
            .map_err(|e| fail(&mut record, ReloadError::Refused(e.words())))?;
        if !report.ok() {
            return Err(fail(&mut record, ReloadError::Check(report)));
        }
        let pin = record.as_deref();
        let (mut store, bindings) = Self::instantiate(
            component_path,
            pin,
            ScriptedDom::new(),
            grant,
            quota,
            fetcher,
            net_origins,
        )
        .map_err(|e| fail(&mut record, ReloadError::Instantiate(format!("{e:#}"))))?;
        let doc = std::mem::replace(&mut self.store.data_mut().dom, ScriptedDom::new());
        let revision = self.store.data().revision;
        store.data_mut().dom = doc;
        store.data_mut().revision = revision;
        if let Err(e) = Self::activate(&mut store, &bindings) {
            self.store.data_mut().dom = std::mem::replace(&mut store.data_mut().dom, ScriptedDom::new());
            return Err(fail(&mut record, ReloadError::Activate(format!("{e:#}"))));
        }
        let old = &self.bindings;
        let _ = guarded(&mut self.store, |store| old.call_deactivate(store));
        self.store = store;
        self.bindings = bindings;
        Ok(())
    }

    pub fn guest_logs(&self) -> &[String] {
        self.store.logs()
    }

    pub fn deliver_event(&mut self, kind: &str, payload: &str) -> wasmtime::Result<TurnOutcome> {
        Ok(match self.call_event(kind, payload)? {
            Ok(batch) => self.commit_batch(batch),
            Err(e) => Self::turn_error(e),
        })
    }

    pub(crate) fn call_event(
        &mut self,
        kind: &str,
        payload: &str,
    ) -> wasmtime::Result<Result<ApplyBatch, TurnError>> {
        let ev = Event {
            kind: kind.to_string(),
            payload: payload.to_string(),
        };
        self.store.data_mut().fetches_this_turn = 0;
        let bindings = &self.bindings;
        guarded(&mut self.store, |store| turn(bindings, store, ev))
    }

    pub(crate) fn commit_batch(&mut self, batch: ApplyBatch) -> TurnOutcome {
        let h = self.store.data_mut();
        match dom_view::apply(&mut h.dom, &mut h.revision, batch) {
            Ok(rev) => TurnOutcome::Applied(rev),
            Err(e) => Self::turn_error(e),
        }
    }

    pub(crate) fn turn_error(e: TurnError) -> TurnOutcome {
        match e {
            TurnError::RevisionConflict(c) => TurnOutcome::Conflict(c),
            TurnError::UnknownNode(id) => TurnOutcome::UnknownNode(id),
            TurnError::Refused(w) => TurnOutcome::Refused(w),
        }
    }

    pub fn dom(&self) -> &ScriptedDom {
        &self.store.data().dom
    }

    pub fn revision(&self) -> u64 {
        self.store.data().revision
    }

    pub fn detach(mut self) -> wasmtime::Result<ScriptedDom> {
        let bindings = &self.bindings;
        guarded(&mut self.store, |store| bindings.call_deactivate(store))?;
        Ok(self.store.into_data().dom)
    }
}
