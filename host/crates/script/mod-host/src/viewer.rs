use authority_host::GRAPH_SNAPSHOT_AND_FACETS;
use document_host::mod_loader::InstallRecord;
use graphshell_endpoint::values::{Convert, Cross};
use guest_sandbox::GuestStore;
use vector_sheet::VectorSheet;
use wasmtime::Engine;

use crate::{Limits, MAX_DOCUMENT_BYTES, MAX_PAYLOAD_BYTES};

mod world {
    wasmtime::component::bindgen!({
        path: "../wit",
        world: "viewer-guest",
        exports: { default: async },
        imports: { default: async },
        with: {
            "mere:script/log": guest_sandbox::log,
            "mere:script/caps": guest_sandbox::caps,
        },
    });
}
use graphshell_endpoint::values::viewer as wit;
use world::ViewerGuest;

graphshell_endpoint::cross_scenes!(world::mere::script::scenes);
graphshell_endpoint::cross_sheets!(world::mere::script::sheets);
graphshell_endpoint::cross_viewer!(world::exports::mere::script::viewer);

#[derive(Clone, Debug, PartialEq)]
pub struct ViewedScene {
    pub scene: sceno::Scene,
    pub sheet: VectorSheet,
    pub width: f32,
    pub height: f32,
    pub description: String,
}

impl ViewedScene {
    pub fn region_labels(&self) -> Vec<String> {
        self.scene
            .regions
            .iter()
            .map(|r| r.label.clone().unwrap_or_default())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewFailure {
    Refused(String),
    Trapped(String),
    TooLarge(String),
    Malformed(String),
}

impl ViewFailure {
    pub fn drops_instance(&self) -> bool {
        matches!(self, Self::Trapped(_))
    }
}

impl std::fmt::Display for ViewFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) => write!(f, "refused: {why}"),
            Self::Trapped(why) => write!(f, "trapped: {why}"),
            Self::TooLarge(why) => write!(f, "too large: {why}"),
            Self::Malformed(why) => write!(f, "malformed view: {why}"),
        }
    }
}

impl std::error::Error for ViewFailure {}

pub struct ViewerHost {
    store: GuestStore<()>,
    bindings: ViewerGuest,
    title: String,
}

impl ViewerHost {
    pub fn attach_bytes(
        engine: &Engine,
        bytes: &[u8],
        record: Option<&InstallRecord>,
        granted: Vec<String>,
        limits: Limits,
    ) -> wasmtime::Result<Self> {
        let (component, linker) = crate::admit(engine, bytes, record)?;
        let mut store = crate::new_store(engine, granted, limits)?;
        let bindings =
            store.run(|store| ViewerGuest::instantiate_async(store, &component, &linker))?;
        let viewer = bindings.mere_script_viewer();
        let claim = store.run(|store| viewer.call_describe(store))?;
        if claim.graph_format != GRAPH_SNAPSHOT_AND_FACETS {
            wasmtime::bail!(
                "the viewer reads '{}', not '{GRAPH_SNAPSHOT_AND_FACETS}'",
                claim.graph_format
            );
        }
        Ok(Self {
            store,
            bindings,
            title: claim.title,
        })
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn set_tick(&mut self, at: std::time::Duration) {
        self.store.set_tick(at);
    }

    pub fn logs(&self) -> &[String] {
        self.store.logs()
    }

    pub fn view(&mut self, graph: &[u8], width: f32) -> Result<ViewedScene, ViewFailure> {
        if graph.len() > MAX_DOCUMENT_BYTES {
            return Err(ViewFailure::TooLarge(format!(
                "the graph is {} bytes; the cap is {MAX_DOCUMENT_BYTES}",
                graph.len()
            )));
        }
        let viewer = self.bindings.mere_script_viewer();
        let result = self
            .store
            .run(|store| viewer.call_view(store, graph, wit::ViewAsk { width }.cross()))
            .map_err(|trap| ViewFailure::Trapped(crate::first_line(&trap)))?;
        checked(result.map_err(ViewFailure::Refused)?.cross())
    }
}

fn checked(view: wit::ViewResult) -> Result<ViewedScene, ViewFailure> {
    let bytes = view.encoded_len();
    if bytes > MAX_PAYLOAD_BYTES {
        return Err(ViewFailure::TooLarge(format!(
            "the view is {bytes} bytes; the cap is {MAX_PAYLOAD_BYTES}"
        )));
    }
    let malformed = |name: &str, why: String| ViewFailure::Malformed(format!("{name}: {why}"));
    Ok(ViewedScene {
        scene: view.scene.convert().map_err(|e| malformed("scene", e))?,
        sheet: view.sheet.convert().map_err(|e| malformed("sheet", e))?,
        width: view.width,
        height: view.height,
        description: view.description,
    })
}
