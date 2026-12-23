use dramatis_resident::native::NativeIdentityFailure;
use zeroize::Zeroizing;

pub(super) const TITLE: &str = "Djinn · 12 words";

pub(super) fn message(words: &[&str]) -> Zeroizing<String> {
    let mut text = Zeroizing::new(String::with_capacity(512));
    text.push_str("Write these words on paper, in order.\n\n");
    for (place, word) in words.iter().enumerate() {
        text.push_str(&format!("{}.  ", place + 1));
        text.push_str(word);
        text.push('\n');
    }
    text.push_str("\nAnyone who has them can take this persona. Djinn does not keep them.\n\n");
    text.push_str("Have you written them down?");
    text
}

/// Runs a dialog program with the text on its standard input: other users can read a
/// program's arguments.
#[cfg(not(windows))]
fn asked(
    program: &str,
    args: &[&str],
    text: &str,
) -> Result<std::process::Output, NativeIdentityFailure> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let unavailable = |_| NativeIdentityFailure::UiUnavailable;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(unavailable)?;
    let written = child.stdin.take().expect("piped").write_all(text.as_bytes());
    let output = child.wait_with_output().map_err(unavailable)?;
    written.map_err(unavailable)?;
    Ok(output)
}

#[cfg(target_os = "linux")]
pub(super) fn show(backend: &str, text: &str) -> Result<bool, NativeIdentityFailure> {
    let args: &[&str] = match backend {
        "zenity" => &[
            "--text-info", "--title", TITLE, "--width", "460", "--height", "560",
            "--ok-label", "Yes", "--cancel-label", "No",
        ],
        "yad" => &[
            "--text-info", "--title", TITLE, "--width", "460", "--height", "560",
            "--button", "No:1", "--button", "Yes:0",
        ],
        "kdialog" => &["--title", TITLE, "--textbox", "/dev/stdin", "460", "560"],
        _ => return Err(NativeIdentityFailure::UiUnavailable),
    };
    match asked(backend, args, text)?.status.code() {
        Some(0) => Ok(true),
        Some(1 | 252) => Ok(false),
        _ => Err(NativeIdentityFailure::UiUnavailable),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn show(backend: &str, text: &str) -> Result<bool, NativeIdentityFailure> {
    if backend != "applescript" || text.contains(['"', '\\']) {
        return Err(NativeIdentityFailure::UiUnavailable);
    }
    let script = Zeroizing::new(format!(
        "display dialog \"{text}\" with title \"{TITLE}\" buttons {{\"No\", \"Yes\"}} default button \"No\"\n"
    ));
    let output = asked("osascript", &["-"], &script)?;
    if !output.status.success() {
        return Err(NativeIdentityFailure::UiUnavailable);
    }
    Ok(output.stdout.trim_ascii_end().ends_with(b":Yes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_twelve_words_are_numbered_and_fit_one_window() {
        let words = ["mushroom"; 12];
        let text = message(&words);
        assert!(text.contains("\n1.  mushroom\n") && text.contains("\n12.  mushroom\n"));
        assert_eq!(text.matches("mushroom").count(), 12);
        assert!(super::super::fits(&text), "{} lines", text.lines().count());
        assert!(!text.contains(['"', '\'', '`', '\\']), "a window would refuse this text");
    }
}
