use std::cell::RefCell;

use wasmtime::{Engine, Instance, Module, Store};

mod platform {
    use core::sync::atomic::{AtomicPtr, Ordering};

    const SLOTS: usize = 2;
    static TLS: [AtomicPtr<u8>; SLOTS] = [
        AtomicPtr::new(core::ptr::null_mut()),
        AtomicPtr::new(core::ptr::null_mut()),
    ];

    #[unsafe(no_mangle)]
    pub extern "C" fn wasmtime_tls_get(slot: usize) -> *mut u8 {
        TLS[slot].load(Ordering::Relaxed)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasmtime_tls_set(slot: usize, ptr: *mut u8) {
        TLS[slot].store(ptr, Ordering::Relaxed);
    }
}

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

const FAILED: i32 = i32::MIN;

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Vec::<u8>::with_capacity(len).leak().as_mut_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn last_error_ptr() -> *const u8 {
    LAST_ERROR.with(|e| e.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn last_error_len() -> usize {
    LAST_ERROR.with(|e| e.borrow().len())
}

fn run(bytes: &[u8]) -> Result<i32, String> {
    let engine = Engine::default();
    if !engine.is_pulley() {
        return Err("the engine's target is not Pulley".into());
    }
    let step = |what: &str, e: wasmtime::Error| format!("{what}: {e:?}");
    let module =
        unsafe { Module::deserialize(&engine, bytes) }.map_err(|e| step("deserialize", e))?;
    let mut store = Store::new(&engine, ());
    let instance = Instance::new(&mut store, &module, &[]).map_err(|e| step("instantiate", e))?;
    let run = instance
        .get_typed_func::<(), i32>(&mut store, "run")
        .map_err(|e| step("find run", e))?;
    run.call(&mut store, ()).map_err(|e| step("call run", e))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn run_precompiled(ptr: *const u8, len: usize) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    match run(bytes) {
        Ok(value) => value,
        Err(message) => {
            LAST_ERROR.with(|e| *e.borrow_mut() = message);
            FAILED
        },
    }
}
