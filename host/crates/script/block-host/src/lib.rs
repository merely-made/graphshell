use std::path::Path;

pub use guest_sandbox::{
    Budget, MAX_COMPONENT_BYTES, Watchdog, engine_config, guarded_engine, wasmtime, watchdog,
};
use graphshell_endpoint::values::Cross;
use guest_sandbox::{Floor, GuestStore};
use wasmtime::Engine;
use wasmtime::component::Linker;

wasmtime::component::bindgen!({
    path: "../wit",
    world: "block-guest",
    exports: { default: async },
    imports: { default: async },
    with: {
        "mere:script/log": guest_sandbox::log,
        "mere:script/caps": guest_sandbox::caps,
    },
});

pub use graphshell_endpoint::values::block_adapter as wit;

graphshell_endpoint::cross_scenes!(mere::script::scenes);
graphshell_endpoint::cross_sheets!(mere::script::sheets);
graphshell_endpoint::cross_block_adapter!(exports::mere::script::block_adapter);

#[cfg(feature = "test-support")]
pub mod test_support;

pub struct BlockGuestHost {
    store: GuestStore<()>,
    bindings: BlockGuest,
}

impl BlockGuestHost {
    pub fn attach_bytes_blocking(
        engine: &Engine,
        bytes: &[u8],
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let component = guest_sandbox::compile(engine, bytes)?;
        let mut linker = Linker::new(engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Pure)?;
        guest_sandbox::link_log(&mut linker)?;
        guest_sandbox::link_caps(&mut linker)?;
        let mut store = GuestStore::new(engine, Floor::Pure, budget, granted, ())?;
        let bindings =
            store.run(|store| BlockGuest::instantiate_async(store, &component, &linker))?;
        Ok(Self { store, bindings })
    }

    pub fn attach_path_blocking(
        engine: &Engine,
        path: &Path,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let bytes = std::fs::read(path)?;
        Self::attach_bytes_blocking(engine, &bytes, granted, budget)
    }

    pub fn set_tick(&mut self, at: std::time::Duration) {
        self.store.set_tick(at);
    }

    pub fn logs(&self) -> &[String] {
        self.store.logs()
    }

    pub fn describe(&mut self) -> wasmtime::Result<wit::Claim> {
        let adapter = self.bindings.mere_script_block_adapter();
        self.store.run(|store| adapter.call_describe(store)).map(Cross::cross)
    }

    pub fn rows(&mut self, block: wit::Block) -> wasmtime::Result<Result<Vec<wit::Row>, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        let block = block.cross();
        self.store.run(|store| adapter.call_rows(store, &block)).map(Cross::cross)
    }

    pub fn choices(
        &mut self,
        block: wit::Block,
        command: &str,
    ) -> wasmtime::Result<Result<Vec<wit::Change>, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        let block = block.cross();
        self.store.run(|store| adapter.call_choices(store, &block, command)).map(Cross::cross)
    }

    pub fn apply(
        &mut self,
        block: wit::Block,
        command: &str,
        changes: Vec<wit::Change>,
    ) -> wasmtime::Result<Result<Vec<wit::Attr>, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        let (block, changes) = (block.cross(), changes.cross());
        self.store
            .run(|store| adapter.call_apply(store, &block, command, &changes))
            .map(Cross::cross)
    }

    pub fn run(
        &mut self,
        block: wit::Block,
        command: &str,
        arg: &str,
    ) -> wasmtime::Result<Result<wit::RunResult, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        let block = block.cross();
        self.store.run(|store| adapter.call_run(store, &block, command, arg)).map(Cross::cross)
    }

    pub fn view(
        &mut self,
        block: wit::Block,
        ask: wit::ViewAsk,
    ) -> wasmtime::Result<Result<wit::ViewResult, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        let (block, ask) = (block.cross(), ask.cross());
        self.store.run(|store| adapter.call_view(store, &block, &ask)).map(Cross::cross)
    }
}
