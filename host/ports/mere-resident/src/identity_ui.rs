use zeroize::Zeroizing;
#[cfg(feature = "in-process-custody")]
use castellan::custody::OsPresence;
use light_file_dialog::dialog::{Dialog, DialogBackend, InputBox};
use light_file_dialog::{MessageBoxButton, MessageBoxType};
use dramatis_resident::native::NativeIdentityFailure;
use dramatis_resident::identity_ui::NativeIdentityUi;

#[cfg(all(windows, feature = "in-process-custody"))]
mod windows_presence;
mod recovery_words;

const MAX_CONFIRMATION_CHARS: usize = 2000;
const MAX_CONFIRMATION_LINES: usize = 20;

pub(crate) fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let blank = matches!(c, '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}');
        if blank || matches!(c, '\'' | '"' | '`' | '\\' | '[') || c.escape_debug().len() != 1 {
            out.push_str(&format!("[U+{:04X}]", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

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

pub(crate) fn shown_windows_path(path: &str) -> String {
    shown(&path.replace('\\', "/"))
}

pub(crate) fn application_message(app: &str, grant: &str) -> String {
    format!(
        "An application asks for access.\n\nName: {}\n\n{grant}\n\nAllow it? Djinn remembers the answer.",
        shown_name(app)
    )
}

pub(crate) fn fits(message: &str) -> bool {
    message.chars().count() <= MAX_CONFIRMATION_CHARS
        && message.lines().count() <= MAX_CONFIRMATION_LINES
}

#[derive(Clone, Debug, Default)]
pub struct SystemNativeIdentityUi {
    prefer_passphrase: bool,
}

impl SystemNativeIdentityUi {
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

fn masked_input_backend(backend: &DialogBackend) -> bool {
    backend.graphic
        && matches!(
            backend.name.as_str(),
            "windows_wchar" | "applescript" | "kdialog" | "zenity" | "yad"
        )
}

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
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    let value = std::str::from_utf8(&bytes).map_err(|_| NativeIdentityFailure::UiUnavailable)?;
    Ok(Some(Zeroizing::new(value.to_owned())))
}

impl NativeIdentityUi for SystemNativeIdentityUi {
    fn confirm_application(&self, app: &str, grant: &str) -> Result<bool, NativeIdentityFailure> {
        self.confirmation("Djinn · New application", &application_message(app, grant))
    }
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

    fn ask_persona_name(&self, message: &str) -> Result<Option<String>, NativeIdentityFailure> {
        self.require_graphical_backend()?;
        Ok(InputBox::new("Djinn · Persona", message).show())
    }

    fn show_recovery_words(&self, words: &[&str]) -> Result<bool, NativeIdentityFailure> {
        let message = recovery_words::message(words);
        #[cfg(windows)]
        {
            self.confirmation(recovery_words::TITLE, &message)
        }
        #[cfg(not(windows))]
        {
            self.require_graphical_backend()?;
            recovery_words::show(&Self::dialog_backend().name, &message)
        }
    }

    fn ask_recovery_words(
        &self,
        message: &str,
    ) -> Result<Option<Zeroizing<String>>, NativeIdentityFailure> {
        self.password_input(recovery_words::TITLE, message)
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
#[path = "identity_ui/private_restore.rs"]
mod private_restore;

#[cfg(test)]
mod shown_tests {
    use super::{shown, shown_name, shown_windows_path};

    #[test]
    fn printable_text_is_kept_and_everything_else_is_named() {
        assert_eq!(shown("mere/notes custody-v1 café …"), "mere/notes custody-v1 café …");
        assert_eq!(shown("'\"`\\["), "[U+0027][U+0022][U+0060][U+005C][U+005B]");
        assert_eq!(shown("a\n\r\t\0b"), "a[U+000A][U+000D][U+0009][U+0000]b");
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
}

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
