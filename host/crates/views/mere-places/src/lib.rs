//! Portable disclosure and picker. The native or browser owner holds
//! addresses and live grants. This view receives only permitted labels.
pub mod shared;
use cambium::{
    TextFieldMode, TextInput, TitleBarSlot, button, caret_field_children, el, field_element, on_key,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Tool(ToolAction),
    Close,
    Refresh,
    Browse(usize),
    Together(usize),
    Open,
    Inspect,
    Default,
    Name(TextInput),
    Create,
    Search(TextInput),
    Expand,
    Select(usize),
    BeginLink,
    CancelLink,
    Link,
    Withdraw(usize),
    More,
    Back,
    Other,
    EndRead,
    SharePresence,
    Follow(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub related: Option<usize>,
    pub withdraw: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub tools: Option<Tools>,
    pub shown: bool,
    pub busy: bool,
    pub notice: String,
    pub choices: Vec<String>,
    pub browsing: Option<usize>,
    pub together: Vec<usize>,
    pub coverage: Vec<String>,
    pub expanded: bool,
    pub name: TextInput,
    pub search: TextInput,
    pub current: Option<String>,
    pub linking: Option<String>,
    pub can_edit: bool,
    pub rows: Vec<Row>,
    pub next: bool,
    pub prev: bool,
    pub invited: bool,
    pub sharing: bool,
    pub participants: Vec<String>,
    pub other_domains: bool,
    pub temporary: bool,
}

impl Model {
    pub fn visible(&self) -> bool {
        self.shown
    }
}

fn input<S: 'static>(
    model: &TextInput,
    label: &'static str,
    make: fn(TextInput) -> Action,
    act: impl Fn(&mut S, Action) + 'static,
) -> TitleBarSlot<S> {
    let text = model.clone();
    let element=field_element(model,TextFieldMode::SingleLine,caret_field_children(model,&[]))
        .attr("aria-label",label)
        .attr("style","border:1px solid currentColor; padding:6px; min-height:26px; white-space:pre; overflow:hidden");
    Box::new(on_key(element, move |s: &mut S, ev| {
        let mut edited = text.clone();
        if edited.apply_key(&ev, TextFieldMode::SingleLine) {
            act(s, make(edited))
        }
    }))
}

pub fn view<S: 'static>(
    m: &Model,
    act: impl Fn(&mut S, Action) + Clone + 'static,
) -> TitleBarSlot<S> {
    let item = |label: String, action: Action| -> TitleBarSlot<S> {
        let cb = act.clone();
        Box::new(button(label, move |s: &mut S, _| cb(s, action.clone())))
    };
    let mut body: Vec<TitleBarSlot<S>> = vec![];
    if !m.shown {
        return Box::new(el("div", body));
    }
    if let Some(model) = &m.tools {
        return tools(model, act);
    }
    body.push(Box::new(
        el(
            "header",
            (el("h2", "Meres"), item("Close".into(), Action::Close)),
        )
        .attr(
            "style",
            "display:flex;align-items:center;justify-content:space-between",
        ),
    ));
    if !m.notice.is_empty() {
        body.push(Box::new(el("p", m.notice.clone()).attr("role", "status")));
    }
    if m.temporary {
        body.push(item("End temporary access".into(), Action::EndRead));
    }
    if m.busy {
        body.push(Box::new(el("p", "Waiting for the owner…")));
    } else {
        if !m.invited && !m.temporary {
            body.push(item(
                "Run a joint editing tool".into(),
                Action::Tool(ToolAction::Show),
            ));
        }
        if !m.temporary {
            let mut places = vec![item("Refresh".into(), Action::Refresh)];
            for (i, label) in m.choices.iter().enumerate() {
                places.push(item(
                    if m.browsing == Some(i) {
                        format!("Viewing: {label}")
                    } else {
                        label.clone()
                    },
                    Action::Browse(i),
                ));
            }
            body.push(Box::new(
                el("nav", places).attr("aria-label", "Browse a Mere"),
            ));
            if m.browsing.is_some() && m.choices.len() > 1 && !m.invited && m.linking.is_none() {
                let mut buttons = vec![];
                for (i, label) in m.choices.iter().enumerate() {
                    if m.browsing != Some(i) {
                        let caption = if m.together.contains(&i) {
                            "Remove from view"
                        } else {
                            "Use together with"
                        };
                        buttons.push(item(format!("{caption} {label}"), Action::Together(i)));
                    }
                }
                body.push(Box::new(el("div", buttons)));
                if !m.together.is_empty() {
                    body.push(Box::new(el("p","Combined view · read only. Select a single Mere above to open it or change links.")))
                }
            }
            if m.browsing.is_some() && !m.invited && m.together.is_empty() {
                body.push(Box::new(el(
                    "div",
                    (
                        item("Open in this app".into(), Action::Open),
                        item("Use for new work".into(), Action::Default),
                    ),
                )));
            }
            if !m.invited && !m.temporary {
                body.push(Box::new(el(
                    "div",
                    (
                        el("label", "New local Mere"),
                        input(&m.name, "New local Mere", Action::Name, act.clone()),
                        item("Create".into(), Action::Create),
                    ),
                )));
            }
        }
        if m.browsing.is_some() || m.invited {
            for text in &m.coverage {
                body.push(Box::new(el("p", text.clone())));
            }
            if let Some(title) = &m.current {
                body.push(Box::new(el("h3", title.clone())));
                if !m.invited && m.together.is_empty() {
                    body.push(item("Open in Mere viewer…".into(), Action::Inspect));
                }
            }
            if let Some(label) = &m.linking {
                body.push(Box::new(el("p", format!("Link from {label}"))));
                if m.can_edit {
                    body.push(item("Link to selected item".into(), Action::Link));
                }
                body.push(item("Cancel link".into(), Action::CancelLink));
            } else if m.can_edit {
                body.push(item("Link to another item…".into(), Action::BeginLink));
            }
            body.push(item(
                if m.expanded {
                    "Show related only"
                } else {
                    "Explore permitted graph"
                }
                .into(),
                Action::Expand,
            ));
            if m.other_domains {
                body.push(item("Browse another domain…".into(), Action::Other));
            }
            if m.invited {
                body.push(item(
                    if m.sharing {
                        "Stop sharing presence"
                    } else {
                        "Share cursor and selection"
                    }
                    .into(),
                    Action::SharePresence,
                ));
                for (i, p) in m.participants.iter().enumerate() {
                    body.push(item(p.clone(), Action::Follow(i)));
                }
            }
            if m.expanded {
                body.push(input(
                    &m.search,
                    "Find an item",
                    Action::Search,
                    act.clone(),
                ));
            }
            for row in &m.rows {
                let label = match row.related {
                    Some(i) => item(row.label.clone(), Action::Select(i)),
                    None => Box::new(el("span", row.label.clone())) as TitleBarSlot<S>,
                };
                if let Some(i) = row.withdraw {
                    body.push(Box::new(el(
                        "div",
                        (label, item("Remove link".into(), Action::Withdraw(i))),
                    )));
                } else {
                    body.push(label);
                }
            }
            if m.prev {
                body.push(item("Previous".into(), Action::Back));
            }
            if m.next {
                body.push(item("Next".into(), Action::More));
            }
        }
    }
    Box::new(el("section",body).attr("class","mere-places")
        .attr("aria-label","Meres and related items")
        .attr("style","display:flex;flex-direction:column;gap:8px;padding:14px;max-height:80vh;overflow-y:auto;min-width:18em"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolAction {
    Show,
    Path(TextInput),
    Load,
    Toggle(u32),
    Confirm(Vec<u32>),
    Dismiss,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: u32,
    pub label: String,
    pub picked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tools {
    pub editing: bool,
    pub path: TextInput,
    pub message: String,
    pub choices: Vec<Choice>,
    pub next: Option<String>,
    pub finished: bool,
    pub apply: bool,
    pub committing: bool,
}

fn tools<S: 'static>(
    model: &Tools,
    act: impl Fn(&mut S, Action) + Clone + 'static,
) -> TitleBarSlot<S> {
    let item = |label: &str, action: ToolAction| -> TitleBarSlot<S> {
        let cb = act.clone();
        Box::new(button(label.to_owned(), move |s: &mut S, _| {
            cb(s, Action::Tool(action.clone()))
        }))
    };
    let mut body: Vec<TitleBarSlot<S>> = vec![Box::new(el("h2", "Joint editing tool"))];
    if model.editing {
        body.push(Box::new(el("label", "Local Wasm component path")));
        body.push(input(
            &model.path,
            "Local Wasm component path",
            |text| Action::Tool(ToolAction::Path(text)),
            act.clone(),
        ));
        body.push(item("Find shared drafts", ToolAction::Load));
    }
    if !model.message.is_empty() {
        body.push(Box::new(
            el("p", model.message.clone())
                .attr("role", "status")
                .attr("style", "white-space:pre-wrap; overflow-wrap:anywhere"),
        ));
    }
    let mut picked = vec![];
    for row in &model.choices {
        if row.picked {
            picked.push(row.id)
        }
        body.push(Box::new(el(
            "div",
            (
                item(
                    if row.picked { "Exclude" } else { "Include" },
                    ToolAction::Toggle(row.id),
                ),
                el("p", row.label.clone())
                    .attr("style", "white-space:pre-wrap; overflow-wrap:anywhere"),
            ),
        )));
    }
    if let Some(label) = &model.next {
        body.push(item(label, ToolAction::Confirm(picked)))
    }
    if !model.committing {
        body.push(item(
            if model.finished {
                "Back to Meres"
            } else {
                "Cancel"
            },
            ToolAction::Dismiss,
        ))
    }
    Box::new(el("section",body).attr("aria-label","Joint editing tool").attr("style","display:flex;flex-direction:column;gap:8px;padding:14px;max-height:80vh;overflow-y:auto;min-width:18em"))
}
