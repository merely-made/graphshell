// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Native floating geometry for an accepted window close.
use crate::WindowGeometry;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

#[cfg(target_os = "macos")]
pub(super) fn on_exit(window: &dyn Window) -> Option<WindowGeometry> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: Called on the window's event thread, while winit retains the view.
    let view: &objc2_app_kit::NSView = unsafe { handle.ns_view.cast().as_ref() };
    let native = view.window()?;
    if !native.isZoomed() || window.fullscreen().is_some() {
        return None;
    }
    // AppKit owns the user frame. Intermediate animation frames reach winit
    // before isZoomed changes. Recover the actual frame only on accepted exit.
    native.orderOut(None);
    native.zoom(None);
    if native.isZoomed() {
        return None;
    }
    let scale = window.scale_factor();
    let pos = window.outer_position().ok()?.to_logical::<f64>(scale);
    let size = window.surface_size().to_logical::<f64>(scale);
    Some(WindowGeometry {
        position: (pos.x, pos.y),
        size: (size.width, size.height),
        maximized: true,
    })
}

#[cfg(target_os = "windows")]
pub(super) fn on_exit(window: &dyn Window) -> Option<WindowGeometry> {
    use std::mem::size_of;
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        UI::{
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            WindowsAndMessaging::{
                GWL_EXSTYLE, GWL_STYLE, GetMenu, GetWindowLongW, GetWindowPlacement,
                SW_SHOWMAXIMIZED, WINDOWPLACEMENT, WS_EX_TOOLWINDOW,
            },
        },
    };
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let hwnd = handle.hwnd.get() as _;
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: The HWND is borrowed from the live window. Both output structures
    // have the lengths required by Win32.
    unsafe {
        if GetWindowPlacement(hwnd, &mut placement) == 0
            || placement.showCmd != SW_SHOWMAXIMIZED as u32
        {
            return None;
        }
        let normal = placement.rcNormalPosition;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let (mut x, mut y) = (normal.left, normal.top);
        if ex_style & WS_EX_TOOLWINDOW == 0 {
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            ) == 0
            {
                return None;
            }
            x += monitor.rcWork.left - monitor.rcMonitor.left;
            y += monitor.rcWork.top - monitor.rcMonitor.top;
        }
        let dpi = GetDpiForWindow(hwnd);
        let mut frame = RECT::default();
        // Winit extends an undecorated window's client area across its normal
        // frame. Decorated windows reserve the standard non-client insets.
        if dpi == 0
            || (window.is_decorated()
                && AdjustWindowRectExForDpi(
                    &mut frame,
                    GetWindowLongW(hwnd, GWL_STYLE) as u32,
                    i32::from(!GetMenu(hwnd).is_null()),
                    ex_style,
                    dpi,
                ) == 0)
        {
            return None;
        }
        let scale = f64::from(dpi) / 96.0;
        let width = normal.right - normal.left - (frame.right - frame.left);
        let height = normal.bottom - normal.top - (frame.bottom - frame.top);
        (width > 0 && height > 0).then_some(WindowGeometry {
            position: (f64::from(x) / scale, f64::from(y) / scale),
            size: (f64::from(width) / scale, f64::from(height) / scale),
            maximized: true,
        })
    }
}
