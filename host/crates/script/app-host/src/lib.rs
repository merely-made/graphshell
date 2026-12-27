pub mod projection;

use std::future::Future;
use std::path::Path;

pub use guest_sandbox::{Budget, Watchdog, engine_config, guarded_engine, watchdog};
use guest_sandbox::{Floor, Guest, GuestStore};
use settings_wit::bindings::Cross;
use wasmtime::Engine;
use wasmtime::component::{Component, HasSelf, Linker};

wasmtime::component::bindgen!({
    path: "../wit",
    world: "app-core",
    exports: { default: async },
    imports: { default: async },
    with: {
        "mere:script/log": guest_sandbox::log,
        "mere:script/caps": guest_sandbox::caps,
    },
});

mod app_settings {
    wasmtime::component::bindgen!({
        path: "../wit",
        world: "app-settings",
        exports: { default: async },
        imports: { default: async },
        with: {
            "mere:script/log": guest_sandbox::log,
            "mere:script/caps": guest_sandbox::caps,
            "mere:script/actions": crate::mere::script::actions,
        },
    });
}

use app_settings::mere::script::settings as ws;

settings_wit::cross_settings!(app_settings::mere::script::settings);

pub type Settings = Box<dyn settings_wit::bindings::Handler + Send>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Denied(String),
    Unknown(String),
    Malformed(String),
}

impl Refusal {
    fn into_wit(self) -> crate::mere::script::actions::EmitError {
        use crate::mere::script::actions::EmitError as Wit;
        match self {
            Refusal::Denied(why) => Wit::Denied(why),
            Refusal::Unknown(name) => Wit::Unknown(name),
            Refusal::Malformed(why) => Wit::Malformed(why),
        }
    }
}

pub trait ActionSink: Send {
    fn emit(&mut self, name: &str, payload: &str) -> Result<(), Refusal>;
}

pub struct AppHostState<S: ActionSink> {
    sink: S,
    settings: Option<Settings>,
}

impl<S: ActionSink> crate::mere::script::actions::Host for AppHostState<S> {
    async fn emit(
        &mut self,
        action: crate::mere::script::actions::ActionEnvelope,
    ) -> Result<(), crate::mere::script::actions::EmitError> {
        self.sink
            .emit(&action.name, &action.payload)
            .map_err(Refusal::into_wit)
    }
}

impl<S: ActionSink> ws::Host for AppHostState<S> {
    async fn snapshot(&mut self, reference: String) -> Result<ws::SettingsSnapshot, ws::Failure> {
        let Some(settings) = self.settings.as_mut() else {
            return Err(ws::Failure::Unavailable(NO_SETTINGS.into()));
        };
        settings.snapshot(reference).cross()
    }

    async fn write(&mut self, request: ws::WriteRequest) -> ws::WriteOutcome {
        let Some(settings) = self.settings.as_mut() else {
            return ws::WriteOutcome::Unavailable(ws::Refusal {
                request_id: request.request_id,
                message: NO_SETTINGS.into(),
            });
        };
        settings.write(request.cross()).cross()
    }
}

const NO_SETTINGS: &str = "no settings for this participant";

enum Bindings {
    Core(AppCore),
    Settings(app_settings::AppSettings),
}

pub struct AppScript<S: ActionSink + 'static> {
    store: GuestStore<AppHostState<S>>,
    bindings: Bindings,
    budget: Budget,
}

impl<S: ActionSink + 'static> AppScript<S> {
    pub async fn attach(
        engine: &Engine,
        path: &Path,
        sink: S,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let component = guest_sandbox::compile(engine, &std::fs::read(path)?)?;
        Self::attach_component(engine, &component, sink, granted, budget).await
    }

    pub async fn attach_bytes(
        engine: &Engine,
        bytes: &[u8],
        sink: S,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let component = guest_sandbox::compile(engine, bytes)?;
        Self::attach_component(engine, &component, sink, granted, budget).await
    }

    pub async fn attach_with_settings(
        engine: &Engine,
        component: &Component,
        sink: S,
        granted: Vec<String>,
        settings: Settings,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let mut linker = Self::linker(engine)?;
        ws::add_to_linker::<_, HasSelf<AppHostState<S>>>(&mut linker, |g| &mut g.data)?;
        let mut store = Self::store(engine, sink, granted, Some(settings), budget)?;
        let bindings =
            app_settings::AppSettings::instantiate_async(store.armed(), component, &linker).await?;
        Ok(Self {
            store,
            bindings: Bindings::Settings(bindings),
            budget,
        })
    }

    async fn attach_component(
        engine: &Engine,
        component: &Component,
        sink: S,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let linker = Self::linker(engine)?;
        let mut store = Self::store(engine, sink, granted, None, budget)?;
        let bindings = AppCore::instantiate_async(store.armed(), component, &linker).await?;
        Ok(Self {
            store,
            bindings: Bindings::Core(bindings),
            budget,
        })
    }

    fn linker(engine: &Engine) -> wasmtime::Result<Linker<Guest<AppHostState<S>>>> {
        let mut linker = Linker::new(engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Interactive)?;
        guest_sandbox::link_log(&mut linker)?;
        guest_sandbox::link_caps(&mut linker)?;
        crate::mere::script::actions::add_to_linker::<_, HasSelf<AppHostState<S>>>(
            &mut linker,
            |g| &mut g.data,
        )?;
        Ok(linker)
    }

    fn store(
        engine: &Engine,
        sink: S,
        granted: Vec<String>,
        settings: Option<Settings>,
        budget: Budget,
    ) -> wasmtime::Result<GuestStore<AppHostState<S>>> {
        let state = AppHostState { sink, settings };
        GuestStore::new(engine, Floor::Interactive, budget, granted, state)
    }

    pub async fn activate(&mut self) -> wasmtime::Result<()> {
        match &self.bindings {
            Bindings::Core(b) => b.call_activate(self.store.armed()).await,
            Bindings::Settings(b) => b.call_activate(self.store.armed()).await,
        }
    }

    pub async fn on_event(&mut self, kind: &str, payload: &str) -> wasmtime::Result<()> {
        match &self.bindings {
            Bindings::Core(b) => b.call_on_event(self.store.armed(), kind, payload).await,
            Bindings::Settings(b) => b.call_on_event(self.store.armed(), kind, payload).await,
        }
    }

    pub async fn deactivate(&mut self) -> wasmtime::Result<()> {
        match &self.bindings {
            Bindings::Core(b) => b.call_deactivate(self.store.armed()).await,
            Bindings::Settings(b) => b.call_deactivate(self.store.armed()).await,
        }
    }

    pub fn sink(&self) -> &S {
        &self.store.data().sink
    }

    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.store.data_mut().sink
    }

    pub fn logs(&self) -> &[String] {
        self.store.logs()
    }
}

fn wait<R>(budget: Budget, call: impl Future<Output = wasmtime::Result<R>>) -> wasmtime::Result<R> {
    guest_sandbox::block_on(budget.deadline(), Floor::Interactive, call)
}

impl<S: ActionSink + 'static> AppScript<S> {
    pub fn attach_blocking(
        engine: &Engine,
        path: &Path,
        sink: S,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        wait(budget, Self::attach(
            engine,
            path,
            sink,
            granted,
            budget,
        ))
    }

    pub fn attach_with_settings_blocking(
        engine: &Engine,
        component: &Component,
        sink: S,
        granted: Vec<String>,
        settings: Settings,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        wait(budget, Self::attach_with_settings(
            engine,
            component,
            sink,
            granted,
            settings,
            budget,
        ))
    }

    pub fn attach_blocking_bytes(
        engine: &Engine,
        bytes: &[u8],
        sink: S,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        wait(budget, Self::attach_bytes(
            engine,
            bytes,
            sink,
            granted,
            budget,
        ))
    }

    pub fn activate_blocking(&mut self) -> wasmtime::Result<()> {
        wait(self.budget, self.activate())
    }

    pub fn on_event_blocking(&mut self, kind: &str, payload: &str) -> wasmtime::Result<()> {
        wait(self.budget, self.on_event(kind, payload))
    }

    pub fn deactivate_blocking(&mut self) -> wasmtime::Result<()> {
        wait(self.budget, self.deactivate())
    }
}
