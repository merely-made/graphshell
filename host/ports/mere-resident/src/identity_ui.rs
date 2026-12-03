// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Platform dialogs implementing Dramatis's native identity callback.

use std::path::PathBuf;
use zeroize::Zeroizing;
#[cfg(feature = "in-process-custody")]
use castellan::custody::OsPresence;
#[cfg(not(target_os = "linux"))]
use light_file_dialog::dialog::InputBox;
use light_file_dialog::dialog::{Dialog, DialogBackend, OpenFileDialog};
use light_file_dialog::{MessageBoxButton, MessageBoxType};
use dramatis_resident::native::NativeIdentityFailure;
use dramatis_resident::identity_ui::NativeIdentityUi;

const PICKER_START_ENV: &str = "GRAPHSHELL_NATIVE_PICKER_START";

#[cfg(all(windows, feature = "in-process-custody"))]
mod windows_presence;

/// The longest confirmation a dialog shows whole; a longer one is refused,
/// since its end, with the question, would be off the screen. 2,500 of the widest
/// letters after 19 short lines just fit a 1280 by 800 desktop.
const MAX_CONFIRMATION_CHARS: usize = 2000;
const MAX_CONFIRMATION_LINES: usize = 20;

/// `text` from outside Djinn as a confirmation shows it: on one line, with
/// every character a dialog could drop, reorder or interpret named by its code.
/// Quotes and backslashes are among them: dialog backends replace text holding
/// one, or read it as an escape.
pub(crate) fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // `escape_debug` leaves exactly the printable characters as they are.
        // These five look like a space, and U+2800 counts as printable.
        let blank = matches!(c, '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}');
        if blank || matches!(c, '\'' | '"' | '`' | '\\' | '[') || c.escape_debug().len() != 1 {
            out.push_str(&format!("[U+{:04X}]", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// [`shown`] for one name in a list: the characters Djinn's own wording sets
/// names apart with are named too, and so is punctuation outside ASCII, which
/// can look like them: a name cannot read as two, or as a note.
pub(crate) fn shown_name(text: &str) -> String {
    let separates =
        |c: char| matches!(c, ' ' | ',' | '(' | ')') || !(c.is_ascii() || c.is_alphanumeric());
    let mut out = String::with_capacity(text.len());
    for c in shown(text).chars() {
        if separates(c) {
            out.push_str(&format!("[U+{:04X}]", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// [`shown`] for a Windows path, with forward slashes: a Windows file name
/// cannot hold one, so nothing is lost. Elsewhere a backslash is part of a name
/// and [`shown`] codes it.
pub(crate) fn shown_windows_path(path: &str) -> String {
    shown(&path.replace('\\', "/"))
}

/// The question put to the owner about a new application.
pub(crate) fn application_message(app: &str, grant: &str) -> String {
    format!(
        "An application asks for access.\n\nName: {}\n\n{grant}\n\nAllow it? Djinn remembers the answer.",
        shown_name(app)
    )
}

/// Whether a dialog shows `message` whole.
pub(crate) fn fits(message: &str) -> bool {
    message.chars().count() <= MAX_CONFIRMATION_CHARS
        && message.lines().count() <= MAX_CONFIRMATION_LINES
}

/// [`shown`] for a field of unbounded length; a cut is said.
fn shown_field(text: &str) -> String {
    const LONGEST: usize = 256;
    let cut: String = text.chars().take(LONGEST).collect();
    match text.chars().count().saturating_sub(LONGEST) {
        0 => shown(&cut),
        more => format!("{} [cut: {more} more characters]", shown(&cut)),
    }
}

/// Cross-platform system-dialog implementation used by the installed host.
///
/// `light-file-dialog` uses Win32 dialogs on Windows, AppleScript on macOS,
/// and an available graphical dialog provider on Linux. Graphshell refuses
/// its console fallback because stdout belongs exclusively to native
/// messaging.
#[derive(Clone, Debug, Default)]
pub struct SystemNativeIdentityUi {
    picker_start: Option<PathBuf>,
    prefer_passphrase: bool,
}

impl SystemNativeIdentityUi {
    /// Override the initial picker location for an embedding host or receipt.
    pub fn with_picker_start(path: PathBuf) -> Self {
        Self {
            picker_start: Some(path),
            ..Self::default()
        }
    }

    /// Choose the enrolled passphrase directly for native vault unlocks.
    /// This changes prompt selection only; the storage still verifies the credential.
    pub fn with_passphrase_preference(mut self, prefer: bool) -> Self {
        self.prefer_passphrase = prefer;
        self
    }

    fn dialog_backend() -> DialogBackend {
        light_file_dialog::set_verbose(0);
        light_file_dialog::set_silent(1);
        light_file_dialog::set_force_console(0);
        DialogBackend::query()
    }

    fn require_graphical_backend(&self) -> Result<(), NativeIdentityFailure> {
        Self::dialog_backend()
            .graphic
            .then_some(())
            .ok_or(NativeIdentityFailure::UiUnavailable)
    }

    fn confirmation(&self, title: &str, message: &str) -> Result<bool, NativeIdentityFailure> {
        self.require_graphical_backend()?;
        if !fits(message) {
            tracing::warn!("a native confirmation is too long to show whole, so it was not asked");
            return Err(NativeIdentityFailure::UiUnavailable);
        }
        let answer = light_file_dialog::dialog::MessageBox::new(title, message)
            .buttons(MessageBoxType::YesNo)
            .default_button(if cfg!(windows) { 1 } else { 0 })
            .try_show()
            .map_err(|error| {
                tracing::warn!(%error, "native confirmation supplied no decision");
                NativeIdentityFailure::UiUnavailable
            })?;
        Ok(answer == MessageBoxButton::Ok)
    }

    fn password_input(
        &self,
        title: &str,
        message: &str,
    ) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
        let backend = Self::dialog_backend();
        if !masked_input_backend(&backend) {
            return Err(NativeIdentityFailure::UiUnavailable);
        }
        #[cfg(target_os = "linux")]
        {
            linux_password_input(&backend.name, title, message)
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(InputBox::new(title, message)
                .password()
                .show()
                .map(Zeroizing::new))
        }
    }
}

// light-file-dialog 3.21.3's Unix input query delegates to its message-box
// query, which can report dialog/whiptail as graphical. Its xmessage input
// fallback also ignores password mode. Only admit providers with an actual
// masked input implementation; an unknown provider must not collect a secret.
fn masked_input_backend(backend: &DialogBackend) -> bool {
    backend.graphic
        && matches!(
            backend.name.as_str(),
            "windows_wchar" | "applescript" | "kdialog" | "zenity" | "yad"
        )
}

// The library's Unix helpers return `echo 1$szAnswer` through a shell. That
// changes spaces and expands globs in the secret. Invoke the selected masked
// helper with separate arguments and read its exact output instead.
#[cfg(target_os = "linux")]
fn linux_password_input(
    backend: &str,
    title: &str,
    message: &str,
) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
    let mut command = match backend {
        "zenity" | "yad" => {
            let mut command = std::process::Command::new(backend);
            command.args([
                "--entry",
                "--hide-text",
                "--title",
                title,
                "--text",
                message,
            ]);
            command
        },
        "kdialog" => {
            let mut command = std::process::Command::new("kdialog");
            command.args(["--password", message, "--title", title]);
            command
        },
        _ => return Err(NativeIdentityFailure::UiUnavailable),
    };
    let output = command
        .output()
        .map_err(|_| NativeIdentityFailure::UiUnavailable)?;
    let _stderr = Zeroizing::new(output.stderr);
    linux_password_answer(output.status.code(), output.stdout)
}

#[cfg(target_os = "linux")]
fn linux_password_answer(
    status: Option<i32>,
    bytes: Vec<u8>,
) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
    let mut bytes = Zeroizing::new(bytes);
    match status {
        Some(0) => {},
        Some(1) => return Ok(None),
        _ => return Err(NativeIdentityFailure::UiUnavailable),
    }
    // These single-line input helpers append one LF. Preserve every other byte.
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    let value = std::str::from_utf8(&bytes).map_err(|_| NativeIdentityFailure::UiUnavailable)?;
    Ok(Some(Zeroizing::new(value.to_owned())))
}

impl NativeIdentityUi for SystemNativeIdentityUi {
    fn confirm_signing(
        &self,
        pending: &personae::signing::PendingSigningRequest,
        decision: personae::signing::SigningDecision,
    ) -> Result<bool, NativeIdentityFailure> {
        use personae::signing::{RememberApproval, SigningDecision};
        let scope = match decision {
            SigningDecision::Approve {
                remember: RememberApproval::Once,
            } => "Approve this request once?",
            SigningDecision::Approve {
                remember: RememberApproval::UntilIdle,
            } => "Approve for the idle window configured for this key?",
            SigningDecision::Deny => "Deny this signing request?",
        };
        let request = &pending.request;
        let message = format!(
            "Persona: {}\nOperation: {}\nKey: {}\nRequester: {}\nTarget: {}\nPayload digest: {}\n\n{}",
            shown_field(&request.profile),
            shown_field(&request.operation),
            shown_field(&request.public_key_fingerprint),
            shown_field(
                request
                    .authenticated_requester
                    .as_deref()
                    .unwrap_or("not authenticated")
            ),
            shown_field(
                request
                    .authenticated_target
                    .as_deref()
                    .unwrap_or("not authenticated")
            ),
            shown_field(&request.payload_digest),
            scope,
        );
        self.confirmation("Djinn · Signing confirmation", &message)
    }
    fn confirm_application(&self, app: &str, grant: &str) -> Result<bool, NativeIdentityFailure> {
        self.confirmation("Djinn · New application", &application_message(app, grant))
    }
    fn confirm_quarantine(
        &self,
        profile: &str,
        title: &str,
        action: &str,
    ) -> Result<bool, NativeIdentityFailure> {
        self.require_graphical_backend()?;
        let question = if action == "Assign all items to this persona" {
            "Assign this older import namespace to the persona above?\nThis assigns every item without accepting quarantined credentials.".to_string()
        } else if action == "Accept" {
            "Accept this quarantined item?\nIts supported credentials become available for use."
                .to_string()
        } else {
            format!("{action} this quarantined item?")
        };
        let message = format!(
            "Persona: {}\nReview: {}\n\n{question}\nThis decision is made by Djinn.",
            shown_field(profile),
            shown_field(title),
        );
        self.confirmation("Djinn · Quarantine review", &message)
    }
    fn pick_ssh_private_key(&self) -> Result<Option<PathBuf>, NativeIdentityFailure> {
        self.require_graphical_backend()?;
        let mut dialog = OpenFileDialog::new("Import SSH private key")
            .filter_description("OpenSSH private keys");
        let configured_start = self
            .picker_start
            .as_deref()
            .map(|path| path.as_os_str().to_owned())
            .or_else(|| std::env::var_os(PICKER_START_ENV));
        if let Some(start) = configured_start {
            dialog = dialog.default_path(start.to_string_lossy());
        }
        Ok(dialog.show().map(PathBuf::from))
    }

    fn prompt_ssh_private_key_passphrase(
        &self,
    ) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
        self.password_input(
            "Graphshell",
            "Enter the passphrase for the selected SSH private key.",
        )
    }

    /// Windows Hello through personae's gate, which alone mints the proof.
    #[cfg(feature = "in-process-custody")]
    fn verify_presence(&self) -> Result<Option<OsPresence>, NativeIdentityFailure> {
        if self.prefer_passphrase {
            return Ok(None);
        }
        tracing::debug!("checking native presence availability");
        let availability = castellan::custody::unlock::presence_availability();
        tracing::debug!(?availability, "native presence availability answered");
        if !availability.is_available() {
            return Ok(None);
        }
        #[cfg(windows)]
        let verified = windows_presence::verify();
        #[cfg(not(windows))]
        let verified = castellan::custody::unlock::verify_presence("Unlock your identity vault");
        match verified {
            Ok(proof) => Ok(Some(proof)),
            Err(error) => {
                tracing::info!(%error, "presence not verified; asking for the passphrase");
                Ok(None)
            },
        }
    }

    fn prompt_vault_passphrase(&self) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
        self.ask_vault_passphrase("Enter the vault passphrase.")
    }

    fn ask_vault_passphrase(
        &self,
        message: &str,
    ) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
        self.password_input("Identity vault", message)
    }
}

#[cfg(test)]
mod shown_tests {
    use super::{shown, shown_field, shown_name, shown_windows_path};

    #[test]
    fn printable_text_is_kept_and_everything_else_is_named() {
        assert_eq!(shown("mere/notes custody-v1 café …"), "mere/notes custody-v1 café …");
        assert_eq!(shown("'\"`\\["), "[U+0027][U+0022][U+0060][U+005C][U+005B]");
        assert_eq!(shown("a\n\r\t\0b"), "a[U+000A][U+000D][U+0009][U+0000]b");
        // Right-to-left override, zero-width space, line separator, no-break space.
        assert_eq!(shown("\u{202e}\u{200b}\u{2028}\u{a0}"), "[U+202E][U+200B][U+2028][U+00A0]");
    }

    #[test]
    fn a_name_cannot_hold_a_separator_or_a_blank_letter() {
        assert_eq!(shown_name("a, b"), "a[U+002C][U+0020]b");
        assert_eq!(shown_name("a(any"), "a[U+0028]any");
        assert_eq!(shown_name("a\u{ff0c}b\u{201a}c"), "a[U+FF0C]b[U+201A]c");
        assert_eq!(shown_name("mere.gemot/v1-x_y/café"), "mere.gemot/v1-x_y/café");
        for blank in ['\u{115f}', '\u{1160}', '\u{2800}', '\u{3164}', '\u{ffa0}'] {
            assert_eq!(shown(&blank.to_string()), format!("[U+{:04X}]", u32::from(blank)));
        }
    }

    #[test]
    fn a_windows_path_is_shown_with_forward_slashes() {
        assert_eq!(
            shown_windows_path("C:\\Program Files\\Mark's\\app.exe"),
            "C:/Program Files/Mark[U+0027]s/app.exe"
        );
        assert_eq!(shown("/opt/a\\b"), "/opt/a[U+005C]b");
    }

    #[test]
    fn a_cut_field_says_so() {
        assert_eq!(shown_field(&"x".repeat(256)), "x".repeat(256));
        assert!(shown_field(&"x".repeat(300)).ends_with("x [cut: 44 more characters]"));
    }
}

/// Refusal implementation for hosts that deliberately expose no desktop UI.
#[cfg(all(test, feature = "in-process-custody"))]
mod tests {
    use super::*;
    #[test]
    fn password_input_refuses_console_unmasked_and_unknown_backends() {
        for name in [
            "dialog",
            "whiptail",
            "basicinput",
            "gxmessage",
            "xmessage",
            "python3-tkinter",
            "python2-tkinter",
            "unknown",
        ] {
            assert!(
                !masked_input_backend(&DialogBackend {
                    graphic: true,
                    name: name.into()
                }),
                "{name}"
            );
        }
        for name in ["windows_wchar", "applescript", "kdialog", "zenity", "yad"] {
            assert!(
                masked_input_backend(&DialogBackend {
                    graphic: true,
                    name: name.into()
                }),
                "{name}"
            );
            assert!(
                !masked_input_backend(&DialogBackend {
                    graphic: false,
                    name: name.into()
                }),
                "{name}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_password_output_preserves_spaces_quotes_globs_and_unicode() {
        let value = "  New  local fixture * ' \" $() \\ café  ";
        let answer = linux_password_answer(Some(0), format!("{value}\n").into_bytes())
            .unwrap()
            .unwrap();
        assert_eq!(answer.as_str(), value);
        assert_eq!(
            linux_password_answer(Some(0), b"\n".to_vec())
                .unwrap()
                .unwrap()
                .as_str(),
            ""
        );
        assert!(
            linux_password_answer(Some(1), b"discarded".to_vec())
                .unwrap()
                .is_none()
        );
        for status in [Some(2), None] {
            assert!(matches!(
                linux_password_answer(status, vec![]),
                Err(NativeIdentityFailure::UiUnavailable)
            ));
        }
        assert!(matches!(
            linux_password_answer(Some(0), vec![255]),
            Err(NativeIdentityFailure::UiUnavailable)
        ));
    }

    #[test]
    fn preferred_passphrase_does_not_wait_for_os_consent() {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = SystemNativeIdentityUi::default()
                .with_passphrase_preference(true)
                .verify_presence();
            send.send(result).unwrap();
        });
        assert!(
            receive
                .recv_timeout(std::time::Duration::from_secs(2))
                .expect("passphrase selection must not wait for an OS consent dialog")
                .unwrap()
                .is_none()
        );
    }

}
