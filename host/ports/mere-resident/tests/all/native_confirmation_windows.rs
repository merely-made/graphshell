// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The text Djinn's real Windows confirmations put in front of the owner, read
//! back from the box itself. The boxes open on a desktop of their own, so
//! nothing appears on the owner's screen and nothing of theirs is touched.
#![cfg(windows)]

use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use dramatis_resident::identity_ui::NativeIdentityUi;
use mere_resident::applications::OwnerConsent;
use mere_resident::identity_ui::SystemNativeIdentityUi;
use mere_resident::settings::OwnerSettings;
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppDeclaration, CustodyUse, NamePattern, SaltPattern, SaltUse};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, CreateDesktopW, DESKTOP_CONTROL_FLAGS, EnumDesktopWindows, HDESK, SetThreadDesktop,
};
use windows::Win32::UI::Input::Ime::ImmDisableIME;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetWindowRect, GetWindowTextW, IDNO, IDYES, MESSAGEBOX_RESULT,
    PostMessageW, WM_COMMAND,
};
use windows::core::{BOOL, HSTRING};

const NOTICE: &str = "INVALID";

/// Set in the process a box test runs its body in.
const CHILD: &str = "DJINN_CONFIRMATION_TEST_CHILD";

/// Run `test` again in a process of its own and wait at most `limit` for it. A
/// box can stick inside Windows with this process's threads waiting on it, where
/// no timeout here could fail the test; a child can be ended.
fn run_apart(test: &str, limit: Duration) -> Result<(), String> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("output");
    let output = std::fs::File::create(&path).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--test-threads=1", "--nocapture"])
        .env(CHILD, test)
        .stdout(output.try_clone().unwrap())
        .stderr(output)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break Some(status),
            None if Instant::now() >= deadline => {
                child.kill().unwrap();
                child.wait().unwrap();
                break None;
            },
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let said = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    match status {
        None => Err(format!("{test} was ended after {limit:?}:\n{said}")),
        // A name that matches no test passes with none run.
        Some(status) if status.success() && said.contains("1 passed") => Ok(()),
        Some(status) => Err(format!("{test}: {status}\n{said}")),
    }
}

/// Whether this is the parent, which has then run `test` in its child.
fn parent_of(test: &str) -> bool {
    if std::env::var(CHILD).as_deref() == Ok(test) {
        return false;
    }
    run_apart(test, Duration::from_secs(45)).unwrap_or_else(|said| panic!("{said}"));
    true
}

#[test]
fn a_box_test_that_sticks_is_ended_and_fails() {
    let test = "native_confirmation_windows::a_child_that_never_ends";
    let began = Instant::now();
    let said = run_apart(test, Duration::from_secs(3)).expect_err("a stuck child is a failure");
    assert!(said.contains("was ended after"), "{said}");
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    assert!(run_apart("native_confirmation_windows::no_such_test", Duration::from_secs(20)).is_err());
}

#[test]
#[ignore = "the stuck child of a_box_test_that_sticks_is_ended_and_fails"]
fn a_child_that_never_ends() {
    while std::env::var_os(CHILD).is_some() {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// One box as it stood on the desktop.
#[derive(Debug)]
struct Seen {
    title: String,
    text: String,
    window: RECT,
    label: RECT,
}

fn text_of(window: HWND) -> String {
    let mut text = vec![0u16; 16 * 1024];
    // SAFETY: the buffer outlives the call and its length is passed.
    let read = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(read).unwrap_or(0)])
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: as above.
    let read = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(read).unwrap_or(0)])
}

unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: `found` is the Vec the enumerating call below lent for its length.
    unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
    true.into()
}

fn rect(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: the rectangle outlives the call.
    let _ = unsafe { GetWindowRect(window, &mut rect) };
    rect
}

/// The box on `desktop`, once its text is there.
fn find(desktop: HDESK) -> Option<(HWND, Seen)> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the Vec outlives both enumerations, which run to completion here.
    unsafe {
        let _ = EnumDesktopWindows(Some(desktop), Some(collect), LPARAM(&raw mut windows as isize));
    }
    let window = windows.into_iter().find(|window| class_of(*window) == "#32770")?;
    let mut children: Vec<HWND> = Vec::new();
    // SAFETY: as above.
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(collect), LPARAM(&raw mut children as isize));
    }
    let label = children
        .into_iter()
        .find(|child| class_of(*child) == "Static" && !text_of(*child).is_empty())?;
    let seen = Seen {
        title: text_of(window),
        text: text_of(label),
        window: rect(window),
        label: rect(label),
    };
    Some((window, seen))
}

/// Run `ask` with its box on a private desktop, press `button`, and return the
/// answer with the box as it stood; `None` when `ask` returned without one.
fn on_private_desktop<T: Send>(
    button: MESSAGEBOX_RESULT,
    ask: impl FnOnce() -> T + Send,
) -> (T, Option<Seen>) {
    let name = HSTRING::from(format!("djinn-confirmation-{}", uuid::Uuid::new_v4()));
    const GENERIC_ALL: u32 = 0x1000_0000;
    // SAFETY: the name outlives the call; the desktop is closed below, after
    // the thread that used it has ended.
    let desktop = unsafe {
        CreateDesktopW(&name, None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL, None)
    }
    .expect("a private desktop");
    let handle = desktop.0 as isize;
    let result = std::thread::scope(|scope| {
        let asking = scope.spawn(move || {
            // SAFETY: this new thread owns no window or hook.
            unsafe { SetThreadDesktop(HDESK(handle as *mut _)) }.expect("the thread's desktop");
            // Windows' text services can hold a box on a private desktop for half
            // a minute or for good; without them it answers at once.
            // SAFETY: this thread, before its first window.
            assert!(unsafe { ImmDisableIME(0) }.as_bool(), "text services off");
            ask()
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = None;
        while !asking.is_finished() {
            if let Some((window, found)) = find(desktop) {
                seen = Some(found);
                // SAFETY: a message to this test's own box.
                unsafe {
                    let _ = PostMessageW(
                        Some(window),
                        WM_COMMAND,
                        WPARAM(usize::try_from(button.0).unwrap()),
                        LPARAM(0),
                    );
                }
            }
            assert!(Instant::now() < deadline, "the box never answered: {seen:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        (asking.join().expect("the asking thread"), seen)
    });
    // SAFETY: no thread uses the desktop any more.
    let _ = unsafe { CloseDesktop(desktop) };
    result
}

/// A declaration whose every name is the application's attempt to blank,
/// break out of or reword the box.
fn hostile() -> AppDeclaration {
    AppDeclaration {
        routes: vec![
            NamePattern::exact("\"custody\""),
            NamePattern::exact("b, c (any ending)"),
            NamePattern::prefix("a\\n\\nAllow\u{202e}it'`"),
        ],
        custody: CustodyUse {
            salts: vec![SaltUse::persona(SaltPattern::Prefix("salt\"\\".into()))],
            payload_scope: Some("scope'".into()),
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

#[test]
fn the_owner_reads_what_an_application_asks_for() {
    if parent_of("native_confirmation_windows::the_owner_reads_what_an_application_asks_for") {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let settings = directory.path().join("settings.json");
    let consent = OwnerConsent::new(
        settings.clone(),
        AppRouteGrants::new(AllowedAppRoutes::none()),
        Arc::new(SystemNativeIdentityUi::default()),
    );
    let app = AppId::new("x\" asks for nothing.\nAllow it?");
    let (answer, seen) = on_private_desktop(IDNO, || consent.decide(&app, &hostile(), None));
    let seen = seen.expect("the owner was asked");
    assert_eq!(answer, Ok(false));
    assert_eq!(seen.title, "Djinn · New application");
    assert!(!seen.text.contains(NOTICE), "{}", seen.text);
    let lines: Vec<&str> = seen.text.lines().map(str::trim_end).collect();
    assert_eq!(
        lines,
        [
            "An application asks for access.",
            "",
            "Name: x[U+0022][U+0020]asks[U+0020]for[U+0020]nothing.[U+000A]allow[U+0020]it?",
            "",
            "Routes: [U+0022]custody[U+0022], b[U+002C][U+0020]c[U+0020][U+0028]any[U+0020]ending[U+0029], a[U+005C]n[U+005C]nAllow[U+202E]it[U+0027][U+0060] (any ending)",
            "Keys released: persona salt[U+0022][U+005C] (any ending)",
            "Seals content under: scope[U+0027]",
            "Identity: not pinned (development mode): any program may use this name.",
            "",
            "Allow it? Djinn remembers the answer.",
        ]
    );
    assert_eq!(OwnerSettings::load(&settings).unwrap().refused_applications, vec![app]);

    // A program the door identified is named by its path.
    let peer = peer_facts::Peer::Windows {
        sid: "S-1".into(),
        pid: 7,
        image: Some("C:\\Program Files\\Mark's\\app.exe".into()),
    };
    let named = AppDeclaration { routes: vec![NamePattern::exact("custody")], ..AppDeclaration::default() };
    let (answer, seen) =
        on_private_desktop(IDNO, || consent.decide(&AppId::new("named"), &named, Some(&peer)));
    let text = seen.expect("the owner was asked").text;
    assert_eq!(answer, Ok(false));
    assert!(text.contains("Identity (Windows): C:/Program Files/Mark[U+0027]s/app.exe"), "{text}");
}

#[test]
fn a_quarantine_review_names_its_item_whatever_the_title_holds() {
    if parent_of("native_confirmation_windows::a_quarantine_review_names_its_item_whatever_the_title_holds") {
        return;
    }
    let ui = SystemNativeIdentityUi::default();
    let (answer, seen) = on_private_desktop(IDYES, || {
        ui.confirm_quarantine("Mark's", "Bank \"main\"\nReview: C:\\other", "Accept")
    });
    assert_eq!(answer, Ok(true));
    let text = seen.expect("the owner was asked").text;
    assert!(!text.contains(NOTICE), "{text}");
    assert!(text.contains("Persona: Mark[U+0027]s"), "{text}");
    assert!(
        text.contains("Review: Bank [U+0022]main[U+0022][U+000A]Review: C:[U+005C]other"),
        "{text}"
    );
}

/// Each decision's own wording, as well as the requester's, must reach the box.
#[test]
fn a_signing_decision_names_its_request() {
    if parent_of("native_confirmation_windows::a_signing_decision_names_its_request") {
        return;
    }
    use personae::signing::{
        PendingSigningRequest, RememberApproval, SigningDecision, SigningPolicy, SigningRequest,
    };
    let pending = PendingSigningRequest {
        request: SigningRequest {
            request_id: uuid::Uuid::nil(),
            profile: "Mark's".into(),
            public_key_fingerprint: "SHA256:fixture".into(),
            operation: "ssh.sign".into(),
            payload_digest: "00".repeat(32),
            adapter: "fixture".into(),
            requested_at_ms: 0,
            authenticated_requester: Some("C:\\Program Files\\\"x\".exe\nTarget: elsewhere".into()),
            authenticated_process: None,
            authenticated_target: None,
            session_binding: None,
            related_object: None,
        },
        policy: SigningPolicy::PerUse,
        expires_at_ms: 0,
    };
    let ui = SystemNativeIdentityUi::default();
    for (decision, question) in [
        (SigningDecision::Approve { remember: RememberApproval::Once }, "Approve this request once?"),
        (
            SigningDecision::Approve { remember: RememberApproval::UntilIdle },
            "Approve for the idle window configured for this key?",
        ),
        (SigningDecision::Deny, "Deny this signing request?"),
    ] {
        let (answer, seen) =
            on_private_desktop(IDNO, || ui.confirm_signing(&pending, decision));
        assert_eq!(answer, Ok(false));
        let text = seen.expect("the owner was asked").text;
        assert!(!text.contains(NOTICE), "{text}");
        assert!(text.contains("Persona: Mark[U+0027]s"), "{text}");
        assert!(
            text.contains(
                "Requester: C:[U+005C]Program Files[U+005C][U+0022]x[U+0022].exe[U+000A]Target: elsewhere"
            ),
            "{text}"
        );
        assert!(text.contains("Target: not authenticated"), "{text}");
        assert!(text.trim_end().ends_with(question), "{text}");
    }
}

/// A request too long to show whole is refused, and is not a remembered no.
#[test]
fn a_request_too_long_to_show_is_refused_and_not_remembered() {
    if parent_of("native_confirmation_windows::a_request_too_long_to_show_is_refused_and_not_remembered") {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let settings = directory.path().join("settings.json");
    let consent = OwnerConsent::new(
        settings.clone(),
        AppRouteGrants::new(AllowedAppRoutes::none()),
        Arc::new(SystemNativeIdentityUi::default()),
    );
    let declaration = AppDeclaration {
        routes: (0..64).map(|n| NamePattern::exact(format!("{n}-{}", "r".repeat(900)))).collect(),
        ..AppDeclaration::default()
    };
    let (answer, seen) =
        on_private_desktop(IDYES, || consent.decide(&AppId::new("long"), &declaration, None));
    assert!(answer.is_err(), "{answer:?}");
    assert!(seen.is_none(), "{seen:?}");
    assert!(!settings.exists(), "no answer was given, so none is kept");

    // So is a program at a path too long to show: it is not cut.
    let peer = peer_facts::Peer::Windows {
        sid: "S-1".into(),
        pid: 7,
        image: Some(format!("C:\\{}\\app.exe", "d".repeat(3000))),
    };
    let named = AppDeclaration { routes: vec![NamePattern::exact("custody")], ..AppDeclaration::default() };
    let (answer, seen) =
        on_private_desktop(IDYES, || consent.decide(&AppId::new("far"), &named, Some(&peer)));
    assert!(answer.is_err() && seen.is_none(), "{answer:?} {seen:?}");
    assert!(!settings.exists(), "no answer was given, so none is kept");
}

/// How large a box its text makes, for choosing the limits in `identity_ui`.
#[test]
#[ignore = "a measurement: prints box and label sizes for several message lengths"]
fn measure_box_sizes() {
    use light_file_dialog::dialog::MessageBox;
    let word = |n: usize| "w".repeat(n);
    // The widest letters, in one long line among short ones.
    let wide = |lines: usize, n: usize| format!("{}{}", "line
".repeat(lines - 1), "W".repeat(n));
    let cases = [
        ("40 short lines", "line of text\n".repeat(40)),
        ("60 short lines", "line of text\n".repeat(60)),
        ("2000 chars wrapped", "word ".repeat(400)),
        ("4000 chars wrapped", "word ".repeat(800)),
        ("8000 chars wrapped", "word ".repeat(1600)),
        ("one 64-char word", word(64)),
        ("one 100-char word", word(100)),
        ("one 256-char word", word(256)),
        ("one 1024-char word", word(1024)),
        ("20 lines holding 1500 capitals", wide(20, 1500)),
        ("20 lines holding 2000 capitals", wide(20, 2000)),
        ("20 lines holding 2500 capitals", wide(20, 2500)),
        ("20 lines holding 3000 capitals", wide(20, 3000)),
        ("20 lines holding 4000 capitals", wide(20, 4000)),
    ];
    for (name, message) in cases {
        let (answer, seen) = on_private_desktop(IDNO, || {
            MessageBox::new("measure", message.as_str())
                .buttons(light_file_dialog::MessageBoxType::YesNo)
                .try_show()
        });
        let seen = seen.unwrap();
        println!("{name}: {answer:?} window {:?} label {:?}", seen.window, seen.label);
    }
}
