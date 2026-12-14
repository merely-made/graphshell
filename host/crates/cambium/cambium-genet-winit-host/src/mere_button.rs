// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Summon the owner's window without receiving a roster or opening a store.
use cambium::{TitleBarSlot, icon_button};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn mere_button<State: 'static>(
    focus: impl Fn(&State) -> Option<cambium::MereFocus> + 'static,
) -> TitleBarSlot<State> {
    mere_button_action(move |state| open_mere_panel(focus(state)))
}

/// Event-loop hosts resolve the original window and its active surface on dispatch.
pub fn mere_button_action<State: 'static>(
    activate: impl Fn(&mut State) + 'static,
) -> TitleBarSlot<State> {
    Box::new(
        icon_button("◎", "Mere", move |state: &mut State, _| activate(state))
            .attr("class", "mere-title-button")
            .attr("data-action", "open-mere-panel")
            .attr("aria-haspopup", "dialog"),
    )
}

pub fn open_mere_panel(focus: Option<cambium::MereFocus>) {
    let address = match focus {
        Some(focus) => {
            let mut address = format!(
                "{}@{}",
                focus.domain,
                focus.mere_id.as_deref().unwrap_or("unverified")
            );
            if let Some(graph) = focus.graph {
                address.push('/');
                address.push_str(&graph);
            }
            address
        },
        None => "@local".into(),
    };
    std::thread::spawn(move || {
        let mut command = Command::new(resident_binary());
        command
            .arg("--show-mere-panel")
            .arg(address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        if !command.status().is_ok_and(|status| status.success()) {
            light_file_dialog::message_box(
                Some("Mere"),
                Some(
                    "The Mere window is unavailable. Check that Djinn is running and the desktop panel is installed.",
                ),
                light_file_dialog::MessageBoxType::Ok,
                light_file_dialog::IconType::Info,
                1,
            );
        }
    });
}

fn resident_binary() -> PathBuf {
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let installed = PathBuf::from(local).join("Djinn/bin/djinn.exe");
        if installed.is_file() {
            return installed;
        }
    }
    #[cfg(unix)]
    if let Some(data) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
    {
        let installed = data.join("djinn/bin/djinn");
        if installed.is_file() {
            return installed;
        }
    }
    PathBuf::from("djinn")
}
