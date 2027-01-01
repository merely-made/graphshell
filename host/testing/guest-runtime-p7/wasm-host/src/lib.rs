use std::cell::RefCell;

use wasmtime::Config;

#[path = "../../shared/allocations.rs"]
mod allocations;
#[path = "../../shared/config.rs"]
mod config;
#[path = "../../shared/document_host.rs"]
mod document_host;
#[path = "../../shared/driver.rs"]
mod driver;
#[path = "../../shared/projection_host.rs"]
mod projection_host;
#[path = "../../shared/stubs.rs"]
mod stubs;
#[path = "../../shared/transfer.rs"]
mod transfer;

mod platform {
    /// Wasmtime's custom-fiber entry address is an indirect function index,
    /// not a linear-memory address. Keep the typed call inside this module.
    #[unsafe(no_mangle)]
    pub extern "C" fn enter_fiber(
        entry: extern "C" fn(*mut u8, *mut u8) -> *mut u8,
        arg: *mut u8,
        top: *mut u8,
    ) -> *mut u8 {
        entry(arg, top)
    }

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
    static RUNTIME: RefCell<Option<driver::Runtime>> = const { RefCell::new(None) };
    static ANSWER: RefCell<String> = const { RefCell::new(String::new()) };
}

const FAILED: i32 = -1;

fn answer(text: String) {
    ANSWER.with(|a| *a.borrow_mut() = text);
}

fn with_runtime(f: impl FnOnce(&mut driver::Runtime) -> wasmtime::Result<String>) -> i32 {
    RUNTIME.with(|r| {
        let mut r = r.borrow_mut();
        let Some(rt) = r.as_mut() else {
            answer("init was not called".into());
            return FAILED;
        };
        match f(rt) {
            Ok(text) => {
                answer(text);
                0
            },
            Err(error) => {
                answer(format!("{error:?}"));
                FAILED
            },
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// The caller returns exactly one buffer from alloc with its original length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free(ptr: *mut u8, len: usize) {
    // SAFETY: each host invocation owns its input buffers until it returns.
    unsafe { drop(Box::from_raw(core::ptr::slice_from_raw_parts_mut(ptr, len))) }
}

#[unsafe(no_mangle)]
pub extern "C" fn shutdown() -> i32 {
    // Dropping a store may resume its parked worker to let it exit.
    FRAME.with(|frame| drop(frame.take()));
    RUNTIME.with(|rt| drop(rt.take()));
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn answer_ptr() -> *const u8 {
    ANSWER.with(|a| a.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn answer_len() -> usize {
    ANSWER.with(|a| a.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn init() -> i32 {
    let mut plain = Config::new();
    config::embedded(&mut plain);
    let mut guarded = Config::new();
    config::embedded(&mut guarded);
    config::guarded(&mut guarded);
    match driver::Runtime::new(&plain, &guarded) {
        Ok(rt) => {
            let pulley = rt.is_pulley();
            RUNTIME.with(|r| *r.borrow_mut() = Some(rt));
            answer(format!("{{\"pulley\":{pulley}}}"));
            0
        },
        Err(error) => {
            answer(format!("{error:?}"));
            FAILED
        },
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn load(slot: u32, ptr: *const u8, len: usize) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    with_runtime(|rt| unsafe { rt.load(slot, bytes) }.map(|()| "{}".into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn projection_start() -> i32 {
    with_runtime(|rt| rt.projection_start().map(|()| "{}".into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn projection_run() -> i32 {
    with_runtime(|rt| rt.projection_run())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn turn(ptr: *const u8, len: usize) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    let request = String::from_utf8_lossy(bytes).into_owned();
    with_runtime(|rt| Ok(rt.turn(&request)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn script_attach(ptr: *const u8, len: usize) -> i32 {
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    let request = String::from_utf8_lossy(bytes).into_owned();
    with_runtime(|rt| Ok(rt.script_attach(&request)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn script_deliver(
    kind: *const u8,
    kind_len: usize,
    payload: *const u8,
    payload_len: usize,
) -> i32 {
    let (kind, payload) = unsafe {
        (
            core::slice::from_raw_parts(kind, kind_len),
            core::slice::from_raw_parts(payload, payload_len),
        )
    };
    let (kind, payload) = (
        String::from_utf8_lossy(kind),
        String::from_utf8_lossy(payload),
    );
    with_runtime(|rt| Ok(rt.script_deliver(&kind, &payload)))
}

#[unsafe(no_mangle)]
pub extern "C" fn script_detach() -> i32 {
    with_runtime(|rt| {
        rt.script_detach();
        Ok("{}".into())
    })
}

// The browser supplies the fixture in bounded reads, not a giant JS array
// or base64 string. It remains private to this host until verification.
#[derive(Default)]
struct Frame {
    _lease: Option<chirograph::budget::Lease>,
    input: Vec<u8>,
    expected: usize,
    ready: Option<bytes::Bytes>,
}
thread_local! { static FRAME: RefCell<Frame> = RefCell::default(); }

#[unsafe(no_mangle)]
pub extern "C" fn frame_start(n: usize) -> i32 {
    with_runtime(|rt| {
        wasmtime::ensure!(n > 0 && n <= transfer::TOTAL, "source budget");
        let lease = rt.budget.reserve(n)?;
        let mut input = Vec::new();
        input
            .try_reserve_exact(n)
            .map_err(|_| wasmtime::Error::msg("input allocation"))?;
        FRAME.with(|frame| {
            frame.replace(Frame {
                input,
                _lease: Some(lease),
                expected: n,
                ready: None,
            })
        });
        Ok("{}".into())
    })
}

/// # Safety
/// The input is an alloc-owned buffer borrowed for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn frame_push(ptr: *const u8, len: usize) -> i32 {
    with_runtime(|_| {
        FRAME.with_borrow_mut(|frame| {
            wasmtime::ensure!(
                frame.ready.is_none()
                    && len > 0
                    && len <= 65536
                    && len <= frame.expected - frame.input.len(),
                "invalid input chunk"
            );
            // SAFETY: PulleyHost owns the range until this call returns.
            frame
                .input
                .extend_from_slice(unsafe { core::slice::from_raw_parts(ptr, len) });
            if frame.input.len() == frame.expected {
                frame.ready = Some(std::mem::take(&mut frame.input).into());
            }
            Ok("{}".into())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn transfer(nodes: usize, scenario: u32) -> i32 {
    with_runtime(|rt| {
        let source = FRAME
            .with_borrow(|frame| frame.ready.clone())
            .ok_or_else(|| wasmtime::Error::msg("truncated input"))?;
        rt.transfer(source, nodes, scenario)
    })
}
