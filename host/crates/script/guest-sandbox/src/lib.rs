mod budget;
mod engine;
mod floor;
mod guest;
mod wait;

mod bindings {
    wasmtime::component::bindgen!({
        path: "../wit",
        inline: "
            package mere:sandbox;
            world shared {
                import mere:script/log@0.1.0;
                import mere:script/caps@0.1.0;
            }
        ",
    });
}

pub use bindings::mere::script::{caps, log};
pub use budget::Budget;
pub use engine::{
    MAX_COMPONENT_BYTES, WATCHDOG_TICK, Watchdog, compile, engine_config, guarded_engine, watchdog,
};
pub use floor::{Floor, link_wasi, offers};
pub use guest::{Guest, GuestStore, link_caps, link_log};
pub use wait::{Waits, block_on, pause};
pub use wasmtime;
