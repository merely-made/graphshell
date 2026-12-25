use cambium::{AnyView, GenetCtx, GenetElement, TextInput, clickable, el, lens, text_field_typed};
use wasi_host::{Network, Role};

use super::{ClosePolicy, Exit, Pane, Tail};

pub type Element = Box<dyn AnyView<Pane, (), GenetCtx, GenetElement>>;
pub const CSS: &str = include_str!("pane.css");

fn line(class: &'static str, text: impl Into<String>) -> Element {
    Box::new(el::<_, Pane, ()>("div", text.into()).attr("class", class))
}

fn button(label: &'static str, action: fn(&mut Pane)) -> Element {
    Box::new(clickable(
        el::<_, Pane, ()>("button", label).attr(
            "class",
            if matches!(label, "Run" | "New run" | "Send line") {
                "wasi-primary"
            } else {
                "wasi-button"
            },
        ),
        move |state: &mut Pane, _| action(state),
    ))
}

fn row(children: Vec<Element>) -> Element {
    Box::new(el::<_, Pane, ()>("div", children).attr("class", "wasi-row"))
}

fn counted(n: usize, unit: &str) -> String {
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

fn channel(name: &'static str, data: &Tail) -> Element {
    let lost = if data.omitted == 0 {
        String::new()
    } else {
        format!(" · {} hidden", counted(data.omitted, "earlier byte"))
    };
    let count = data.bytes.len() + data.omitted;
    let title = format!("{name}  ·  {}{lost}", counted(count, "byte"));
    // Never parse terminal control sequences or markup as active content.
    let text = String::from_utf8_lossy(&data.bytes)
        .chars()
        .map(|c| {
            if c.is_control() && !matches!(c, '\n' | '\t') {
                '�'
            } else {
                c
            }
        })
        .collect::<String>();
    Box::new(
        el::<_, Pane, ()>(
            "section",
            (
                line("wasi-caption", title),
                el("pre", text).attr("class", "wasi-bytes"),
            ),
        )
        .attr("class", "wasi-stream"),
    )
}

fn send(state: &mut Pane) {
    let Some(view) = state.view else { return };
    let mut bytes = state.field.text().as_bytes().to_vec();
    bytes.push(b'\n');
    let mut runs = state.host.0.runs.borrow_mut();
    if !runs.focus_input(view) {
        state.notice = "Input is closed.".into();
        return;
    }
    match runs.write(view, &bytes) {
        Ok(n) if n == bytes.len() => {
            state.field = TextInput::new("");
            state.notice.clear();
        },
        Ok(n) => {
            // The remaining bytes can start inside a UTF-8 character.
            state.unsent = bytes.split_off(n);
            state.notice = "Input full. Send the remaining bytes when ready.".into();
            state.field = TextInput::new("");
        },
        Err(e) => state.notice = format!("Could not send input: {e}"),
    }
}

fn retry(state: &mut Pane) {
    let Some(view) = state.view else { return };
    let mut runs = state.host.0.runs.borrow_mut();
    if !runs.focus_input(view) {
        state.notice = "Input is closed.".into();
        return;
    }
    match runs.write(view, &state.unsent) {
        Ok(n) => {
            state.unsent.drain(..n);
            if state.unsent.is_empty() {
                state.notice.clear();
            }
        },
        Err(e) => state.notice = format!("Could not send input: {e}"),
    }
}

fn end_input(state: &mut Pane) {
    let Some(view) = state.view else { return };
    let mut runs = state.host.0.runs.borrow_mut();
    if runs.focus_input(view) && runs.end_input(view) {
        state.eof = true;
        state.notice = "End of input sent.".into();
    } else {
        state.notice = "Input is closed.".into();
    }
}

fn save(state: &mut Pane) {
    if state.busy() {
        return;
    }
    let save = state.host.0.save.borrow().clone();
    if let (Some(save), Some(key)) = (save, state.binding()) {
        state.notice = match save(&state.path, key) {
            Ok(()) => "Binding saved. Launch will check the file and permissions again.".into(),
            Err(e) => e,
        };
    }
}

fn status(state: &Pane) -> String {
    if let Some(ticket) = &state.ticket {
        return if ticket.dispatch.is_some() {
            "Checking launch…"
        } else {
            "Inspecting…"
        }
        .into();
    }
    match state.exit() {
        Some(Exit::Code(code)) => format!("Exited · {code}"),
        Some(Exit::Cancelled) => "Stopped".into(),
        Some(Exit::Failed(_)) => "Failed".into(),
        None if state.stopping => "Stopping…".into(),
        None if state.view.is_some() => "Running".into(),
        None if state.runnable() => "Ready".into(),
        None => "Unavailable".into(),
    }
}

fn controls(state: &Pane) -> Element {
    if state.confirming {
        return row(vec![
            line("wasi-label", "Last view of this run"),
            button("Stop and close", |s| {
                s.close(ClosePolicy::Stop);
            }),
            button("Keep running locally", |s| {
                s.close(ClosePolicy::KeepLocal);
            }),
            button("Cancel", |s| s.confirming = false),
        ]);
    }
    let mut buttons = Vec::new();
    if state.busy() {
        if state.ticket.is_some() {
            buttons.push(button("Cancel", Pane::stop));
        } else if !state.stopping {
            buttons.push(button("Stop", Pane::stop));
        }
    } else if state.runnable() {
        buttons.push(button(
            if state.view.is_some() {
                "New run"
            } else {
                "Run"
            },
            Pane::run,
        ));
        if state.host.0.save.borrow().is_some() {
            buttons.push(button("Save binding", save));
        }
    }
    if !state.busy() && !state.path.as_os_str().is_empty() {
        buttons.push(button("Inspect again", |s| s.check(None)));
    }
    if state.report.is_some() {
        buttons.push(button(
            if state.expanded {
                "Hide interfaces"
            } else {
                "Show interfaces"
            },
            |s| s.expanded = !s.expanded,
        ));
    }
    if state.view.is_some() && state.ticket.is_none() {
        buttons.push(button("Close view", |s| {
            s.close(s.policy);
        }));
    }
    row(buttons)
}

fn inputs(state: &Pane) -> Vec<Element> {
    let input = &state.inputs;
    let stdin = if input.live_stdin {
        "interactive".into()
    } else if input.stdin.is_empty() {
        "closed".into()
    } else {
        counted(input.stdin.len(), "byte")
    };
    let mut detail = vec![line(
        "wasi-label",
        format!(
            "Input: {stdin}   ·   Network: {}   ·   Time limit: {} ms",
            if input.network == Network::default() {
                "off"
            } else {
                "limited to the grants below"
            },
            state.host.0.budget.deadline().as_millis()
        ),
    )];
    for grant in input.network.grants() {
        detail.push(line("wasi-code", grant));
    }
    if input.args.len() > 1 {
        detail.push(line(
            "wasi-code",
            format!("Arguments: {:?}", &input.args[1..]),
        ));
    }
    if !input.environment.is_empty() {
        let names: Vec<_> = input.environment.iter().map(|(k, _)| k).collect();
        detail.push(line("wasi-code", format!("Environment keys: {names:?}")));
    }
    if input.directories.is_empty() {
        detail.push(line("wasi-label", "Folder access: none"));
    }
    for dir in &input.directories {
        detail.push(line(
            "wasi-code",
            format!(
                "{} → {} ({})",
                dir.host.display(),
                dir.guest,
                if dir.writable {
                    "read and write"
                } else {
                    "read only"
                }
            ),
        ));
    }
    detail
}

fn identity(body: &mut Vec<Element>, id: &super::Identity) {
    body.push(line("wasi-digest", format!("Source   {}", id.original.to_oci())));
    if let Some(adapter) = &id.adapter {
        body.push(line(
            "wasi-digest",
            format!(
                "{} ({})   {}",
                adapter.name, adapter.version, adapter.digest.to_oci()
            ),
        ));
        body.push(line("wasi-digest", format!("Component   {}", id.component.to_oci())));
    }
}

fn describe(state: &Pane, body: &mut Vec<Element>) {
    if let Some(report) = &state.report {
        let id = &report.identity;
        let role = match id.role {
            Role::Command02 if id.adapter.is_some() => "Preview 1 → WASI 0.2",
            Role::Command02 => "WASI 0.2",
            Role::Command03 => "WASI 0.3",
            Role::Service02 | Role::Service03 => "HTTP service",
            Role::Middleware03 => "HTTP middleware",
            Role::Other => "Component",
        };
        body.push(line(
            "wasi-label",
            format!(
                "{role}   ·   {}   ·   {}",
                counted(report.imports.len(), "import"),
                counted(report.exports.len(), "export")
            ),
        ));
        identity(body, id);
        if let Some(reason) = &report.unavailable {
            body.push(line("wasi-warning", reason));
        } else {
            body.extend(inputs(state));
        }
    } else if let Some(id) = state.attached_identity.as_ref() {
        identity(body, id);
    }
}

pub fn render(state: &Pane) -> Element {
    if state.closed {
        let mut body = vec![line("wasi-title", "View closed")];
        if state.detached.is_some() {
            body.push(button("Reattach to run", |s| {
                s.reattach();
            }));
        }
        if !state.notice.is_empty() {
            body.push(line("wasi-warning", &state.notice));
        }
        return Box::new(el::<_, Pane, ()>("section", body).attr("class", "wasi-pane"));
    }
    let title = state
        .path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Attached run");
    let mut body = vec![
        line(
            "wasi-caption",
            if state.runnable() || state.view.is_some() {
                "WASI COMMAND"
            } else {
                "WEBASSEMBLY"
            },
        ),
        row(vec![
            line("wasi-title", title),
            line("wasi-status", status(state)),
        ]),
    ];
    describe(state, &mut body);
    body.push(controls(state));
    if !state.notice.is_empty() {
        body.push(line("wasi-warning", &state.notice));
    }
    if let Some(Exit::Failed(detail)) = state.exit() {
        body.push(line("wasi-warning", detail));
    }
    if state.view.is_some() {
        if state.exit().is_none() && state.inputs.live_stdin && !state.eof && !state.stopping {
            if state.unsent.is_empty() {
                body.push(row(vec![
                    Box::new(lens(
                        |input: &mut TextInput| {
                            text_field_typed(input)
                                .attr("aria-label", "Standard input")
                                .attr("class", "wasi-input")
                        },
                        |s: &mut Pane| &mut s.field,
                    )),
                    button("Send line", send),
                    button("End input", end_input),
                ]));
            } else {
                body.push(button("Send remaining bytes", retry));
            }
        }
        body.push(channel("Standard output", &state.output.out));
        body.push(channel("Standard error", &state.output.err));
        if state.output.full {
            body.push(line("wasi-warning", "Output reached the capture limit."));
        }
    }
    if state.expanded
        && let Some(report) = &state.report
    {
        for (heading, names) in [("Exports", &report.exports), ("Imports", &report.imports)] {
            body.push(line("wasi-caption", heading));
            body.push(line("wasi-code", names.join("\n")));
        }
    }
    Box::new(el::<_, Pane, ()>("section", body).attr("class", "wasi-pane"))
}
