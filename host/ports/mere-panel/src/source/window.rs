use super::*;
use cambium::{
    TextFieldMode, TextInput, TitleBarSlot, button, caret_field_children, el, field_element, on_key,
};
use cambium_genet_winit_host::{
    HostHooks, HostOptions, Init, WindowCommands, desktop_window, inert_hooks,
};

struct State {
    file: File,
    title: String,
    commands: WindowCommands,
    wake: Arc<dyn Fn() + Send + Sync>,
    offer: Option<Offer>,
    fields: [TextInput; 3],
    message: String,
}
type View = TitleBarSlot<State>;
type Logic = fn(&State) -> View;
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
fn parse(s: &str) -> Result<Vec<u8>, String> {
    let digits = s
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect::<Vec<_>>();
    if digits.len() % 2 != 0 || !digits.iter().all(u8::is_ascii_hexdigit) {
        return Err("Use two hex digits per byte.".into());
    }
    digits
        .chunks_exact(2)
        .map(|b| u8::from_str_radix(std::str::from_utf8(b).map_err(err)?, 16).map_err(err))
        .collect()
}

impl State {
    fn range(&self) -> Result<Range<usize>, String> {
        let offset = |i: usize| {
            self.fields[i]
                .text()
                .trim()
                .parse::<usize>()
                .map_err(|_| "Use decimal byte offsets.")
        };
        let r = offset(0)?..offset(1)?;
        self.file
            .view()
            .bytes
            .get(r.clone())
            .ok_or("Select a range inside this file.")?;
        Ok(r)
    }
    fn apply(&mut self, f: fn(&mut Self) -> Result<&'static str, String>) {
        self.offer = None;
        self.message = f(self).map(str::to_owned).unwrap_or_else(|e| e);
    }
    fn answer(&mut self, yes: bool) {
        if let Some(o) = &mut self.offer {
            match o.answer(&self.file, yes) {
                Ok(msg) => self.message = msg.into(),
                Err(e) => {
                    self.message = e;
                    self.offer = None;
                },
            }
        }
    }
    fn poll(&mut self) {
        if let Some(o) = &mut self.offer {
            self.message = match o.poll(&mut self.file) {
                Ok(None) => return,
                Ok(Some(msg)) => msg.into(),
                Err(e) => e,
            };
            self.offer = None;
        }
    }
}

fn input(index: usize, label: &'static str, state: &State) -> View {
    let model = &state.fields[index];
    let text = model.clone();
    let element = field_element(
        model,
        TextFieldMode::SingleLine,
        caret_field_children(model, &[]),
    )
    .attr("aria-label", label)
    .attr(
        "style",
        "border:1px solid currentColor;padding:6px;min-width:98px;min-height:24px;white-space:pre;overflow:hidden",
    );
    Box::new(el(
        "div",
        (
            el("label", label),
            on_key(element, move |s: &mut State, ev| {
                let mut edited = text.clone();
                if edited.apply_key(&ev, TextFieldMode::SingleLine) {
                    if s.offer.take().is_some() {
                        s.message = "Offer withdrawn.".into()
                    }
                    s.fields[index] = edited;
                }
            }),
        ),
    ))
}
fn bytes(label: &str, b: &[u8]) -> View {
    Box::new(el("section",(el("strong",label.to_string()),el("pre",hex(b)).attr("style","font-family:monospace;white-space:pre-wrap;overflow-wrap:anywhere;min-height:44px;max-height:155px;overflow:auto"))))
}
fn view(s: &State) -> View {
    let src = s.file.view();
    let status = if s.file.owner.is_dirty(s.file.key) == Some(true) {
        "Unsaved"
    } else {
        "Saved"
    };
    let mut body: Vec<View> = vec![
        Box::new(el(
            "h2",
            format!(
                "{} · {} {} · {status}",
                s.title,
                src.bytes.len(),
                if src.bytes.len() == 1 {
                    "byte"
                } else {
                    "bytes"
                }
            ),
        )),
        Box::new(el(
            "p",
            "Select bytes by decimal offset. The end is excluded.",
        )),
        Box::new(
            el("div", (input(0, "Start", s), input(1, "End", s)))
                .attr("style", "display:flex;gap:18px"),
        ),
    ];
    match s.range() {
        Ok(r) => body.push(bytes("Current selection", &src.bytes[r])),
        Err(reason) => body.push(Box::new(el("p", reason))),
    }
    if let Some(o) = &s.offer {
        if let Some(r) = &o.request {
            body.push(Box::new(el("h3", format!("{} · {}", r.caller, r.tool))));
            let verb = if let Command::Review(Edits::Bytes(edits)) = &r.command {
                if let Ok(after) = s.file.preview(&o.grant, edits) {
                    body.push(bytes("Proposed bytes", &after));
                }
                "Approve this comparison"
            } else {
                "Let this tool read the selection"
            };
            body.push(Box::new(el(
                "div",
                (
                    button(verb, |s: &mut State, _| s.answer(true)),
                    button("Decline", |s: &mut State, _| s.answer(false)),
                ),
            )));
        }
        body.push(Box::new(button("Withdraw offer", |s: &mut State, _| {
            s.apply(|_| Ok("Offer withdrawn."))
        })));
    } else {
        body.push(Box::new(button(
            "Offer selected bytes once",
            |s: &mut State, _| {
                s.apply(|s| {
                    s.offer = Some(Offer::share(s.file.grant(s.range()?)?, s.wake.clone())?);
                    Ok("Waiting for a local tool to request this selection.")
                })
            },
        )));
        body.push(input(2, "Replacement bytes (hex, empty to delete)", s));
        body.push(Box::new(
            el(
                "div",
                (
                    button("Replace selection", |s: &mut State, _| {
                        s.apply(|s| {
                            let r = s.range()?;
                            let value = parse(s.fields[2].text())?;
                            let end = r.start + value.len();
                            s.file.install(
                                &s.file.grant(r.clone())?,
                                &vec![(0, 0, r.len() as u64, value)],
                            )?;
                            s.fields[1] = TextInput::new(end.to_string());
                            Ok("Draft changed.")
                        })
                    }),
                    button("Undo", |s: &mut State, _| {
                        s.apply(|s| {
                            s.file.history(false)?;
                            Ok("Undone.")
                        })
                    }),
                    button("Redo", |s: &mut State, _| {
                        s.apply(|s| {
                            s.file.history(true)?;
                            Ok("Redone.")
                        })
                    }),
                    button("Save", |s: &mut State, _| {
                        s.apply(|s| {
                            s.file.save()?;
                            Ok("Saved.")
                        })
                    }),
                ),
            )
            .attr("style", "display:flex;gap:12px"),
        ));
    }
    body.push(Box::new(el("p", s.message.clone()).attr("role", "status")));
    desktop_window(
        "S",
        "Source",
        &s.commands,
        Box::new(el("main", body).attr("class", "owner-catalog").attr(
            "style",
            "display:flex;flex-direction:column;gap:8px;overflow:auto;max-height:92vh",
        )),
    )
}
pub(crate) fn run(path: &Path) -> Result<(), String> {
    let _ = ostiary::launch::claim();
    let file = File::open(path)?;
    let end = file.view().bytes.len().min(64).to_string();
    let title = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut hooks: HostHooks<State, Logic, View> = inert_hooks();
    hooks.after_wake = Box::new(|ctx| {
        ctx.runner.update(State::poll);
    });
    let options = HostOptions {
        title: format!("Source | {title}"),
        initial_logical_size: (744., 664.),
        window_frame: cambium_genet_winit_host::platform_window_frame(),
        ..Default::default()
    };
    cambium_genet_winit_host::run(
        options,
        move |_, commands, wake| {
            let wake = wake.clone();
            Init {
                state: State {
                    file,
                    title,
                    commands: commands.clone(),
                    wake: Arc::new(move || wake.wake()),
                    offer: None,
                    fields: [
                        TextInput::new("0"),
                        TextInput::new(end),
                        TextInput::default(),
                    ],
                    message: String::new(),
                },
                logic: view as Logic,
                sheet: crate::panel_sheet(),
                fonts: vec![],
                images: vec![],
            }
        },
        hooks,
    )
    .map_err(err)
}
