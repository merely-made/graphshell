use std::ffi::c_void;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification,
};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_CALLBACK, DefWindowProcW, DispatchMessageW, GetMessageW,
    HWND_MESSAGE, MSG, PBT_APMSUSPEND, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_WTSSESSION_CHANGE,
    WNDCLASSW, WTS_SESSION_LOCK,
};
use windows::core::w;

use super::LockSignal;
use super::host::TriggerHost;

static HOST: OnceLock<Arc<TriggerHost>> = OnceLock::new();

pub struct Sources;

pub fn start(host: Arc<TriggerHost>) -> Sources {
    if HOST.set(host).is_err() {
        tracing::warn!("lock trigger sources were already started in this process");
        return Sources;
    }
    if let Err(error) = suspend() {
        tracing::warn!(%error, "suspend will not lock the vault");
    }
    std::thread::Builder::new()
        .name("djinn-session-lock".into())
        .spawn(|| {
            if let Err(error) = session_window() {
                tracing::warn!(%error, "Win+L will not lock the vault");
            }
        })
        .map_err(|error| tracing::warn!(%error, "no session-lock thread"))
        .ok();
    Sources
}

pub async fn idle() -> Option<Duration> {
    crate::conditions::input_idle()
}

fn signal(signal: LockSignal) {
    if let Some(host) = HOST.get() {
        host.signal(signal);
    }
}

unsafe extern "system" fn session_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_WTSSESSION_CHANGE && wparam.0 == WTS_SESSION_LOCK as usize {
        signal(LockSignal::SessionLocked);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn session_window() -> windows::core::Result<()> {
    let class = WNDCLASSW {
        lpfnWndProc: Some(session_proc),
        lpszClassName: w!("DjinnLockTriggers"),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("DjinnLockTriggers"),
            w!("djinn lock triggers"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    }?;
    unsafe { WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) }?;
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        unsafe { DispatchMessageW(&message) };
    }
    Ok(())
}

unsafe extern "system" fn suspend_callback(_context: *const c_void, kind: u32, _setting: *const c_void) -> u32 {
    if kind == PBT_APMSUSPEND {
        signal(LockSignal::Suspending);
    }
    0
}

fn suspend() -> Result<(), String> {
    let parameters: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS =
        Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(suspend_callback),
            Context: std::ptr::null_mut(),
        }));
    let mut registration: *mut c_void = std::ptr::null_mut();
    let status = unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            HANDLE(parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS as *mut c_void),
            &mut registration,
        )
    };
    match status.0 {
        0 => Ok(()),
        code => Err(format!("PowerRegisterSuspendResumeNotification failed ({code})")),
    }
}
