// SPDX-License-Identifier: Zlib
//! Checked message boxes: the text is shown as given or not at all, and only an
//! explicit choice is an answer.

use std::fmt;

/// A native message box supplied no usable answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageBoxError {
    /// No supported graphical backend could be started.
    Unavailable,
    /// The backend would not show this text as given, so it was not asked.
    Unshowable,
    /// The window closed, was canceled, or the backend refused its invocation.
    NoDecision,
    /// The backend terminated abnormally.
    BackendFailed(Option<i32>),
    /// Successful execution did not supply one of the requested answers.
    InvalidResponse,
}

impl fmt::Display for MessageBoxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => f.write_str("native confirmation backend unavailable"),
            Self::Unshowable => f.write_str("native confirmation cannot show this text"),
            Self::NoDecision => f.write_str("native confirmation supplied no decision"),
            Self::BackendFailed(code) => write!(f, "native confirmation failed ({code:?})"),
            Self::InvalidResponse => f.write_str("native confirmation returned an invalid answer"),
        }
    }
}

impl std::error::Error for MessageBoxError {}

/// Whether the Windows and macOS backends show `text` as given. Both replace
/// text holding a quote with a fixed notice, a NUL ends a Win32 string, and
/// AppleScript reads a backslash as an escape.
#[cfg(any(not(target_os = "linux"), test))]
fn showable(text: &str) -> bool {
    !crate::helpers::quote_detected(Some(text))
        && !text.contains('\0')
        && (cfg!(windows) || !text.contains('\\'))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn show(
    title: &str,
    message: &str,
    buttons: crate::MessageBoxType,
    icon: crate::IconType,
    default: i32,
) -> Result<crate::MessageBoxButton, MessageBoxError> {
    use crate::{MessageBoxButton, MessageBoxType};
    // The query title answers instead of asking.
    if title == crate::QUERY_TITLE || !showable(title) || !showable(message) {
        return Err(MessageBoxError::Unshowable);
    }
    if !crate::dialog::DialogBackend::query().graphic {
        return Err(MessageBoxError::Unavailable);
    }
    match crate::dialog_impl::message_box(title, message, buttons, icon, default) {
        1 => Ok(MessageBoxButton::Ok),
        2 if buttons == MessageBoxType::YesNoCancel => Ok(MessageBoxButton::No),
        2 => Ok(MessageBoxButton::Cancel),
        // Win32 answers a Yes/No box with Yes or No; 0 is a box that failed.
        // AppleScript also reports its No as 0, so 0 stays an answer there.
        _ if cfg!(windows) && matches!(buttons, MessageBoxType::Ok | MessageBoxType::YesNo) => {
            Err(MessageBoxError::NoDecision)
        },
        _ => Ok(MessageBoxButton::Cancel),
    }
}

#[cfg(test)]
mod tests {
    use super::showable;

    #[test]
    fn text_a_backend_would_replace_or_cut_is_not_showable() {
        assert!(showable("Name: fixture-app\n\nAllow it?"));
        for text in ["\"app\"", "Mark's", "`app`", "shown\0cut"] {
            assert!(!showable(text), "{text:?}");
        }
        assert_eq!(showable("a\\nb"), cfg!(windows));
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn unshowable_text_is_refused_before_a_box_opens() {
        use crate::dialog::MessageBox;
        for (title, message) in [
            ("title", "\"app\""),
            ("ti'tle", "message"),
            (crate::QUERY_TITLE, "message"),
        ] {
            assert_eq!(
                MessageBox::new(title, message)
                    .buttons(crate::MessageBoxType::YesNo)
                    .try_show(),
                Err(crate::MessageBoxError::Unshowable)
            );
        }
    }
}
