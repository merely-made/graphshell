//! Application binding for the shared picker. Browsing does not switch
//! the owner's working store. Only Event::Open asks it to admit a change.
use crate::choices::{Choices, Opening};
pub use crate::choices::{Location, book};
use crate::client::Client;
use crate::common::{Change, History, Reading};
use mere_places::Row;
pub use mere_places::{Action, Model};
use ostiary::app_admission::AppId;
use ostiary::declaration::AppDeclaration;
use pandect::common_graph::{Edge, Reference};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Open(Location),
    Close,
}

#[derive(Clone)]
struct Config {
    app: String,
    endpoint: String,
    declaration: AppDeclaration,
    active: Option<Location>,
    workspace: String,
}

#[derive(Clone)]
struct State {
    choices: Choices,
    browsing: Option<Location>,
    reading: Option<Reading>,
    notice: String,
    default: Location,
}

enum Request {
    Read,
    Create(String),
    Default(Location),
    Submit(Reading, Change),
}
type Answer = Result<State, String>;
type Pending = Arc<Mutex<mpsc::Receiver<Answer>>>;

#[derive(Default, Clone)]
pub struct Panel {
    config: Option<Config>,
    state: Option<State>,
    pending: Option<Pending>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    model: Model,
    focus: Option<String>,
    selected: Option<Reference>,
    linking: Option<(Reference, Reading, String)>,
    skip: usize,
}

pub fn view<S: 'static>(
    panel: &Panel,
    act: impl Fn(&mut S, Action) + Clone + 'static,
) -> cambium::TitleBarSlot<S> {
    mere_places::view(panel.model(), act)
}

impl std::fmt::Debug for Panel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Panel")
            .field("visible", &self.visible())
            .field("waiting", &self.pending.is_some())
            .finish()
    }
}

impl Panel {
    pub fn model(&self) -> &Model {
        &self.model
    }
    pub fn visible(&self) -> bool {
        self.model.shown
    }
    pub fn set_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.wake = Some(wake)
    }
    pub fn open(
        &mut self,
        app: &str,
        declaration: AppDeclaration,
        endpoint: String,
        workspace: &str,
        active: Option<Location>,
        focus: Option<String>,
    ) {
        *self = Self {
            config: Some(Config {
                app: app.into(),
                endpoint,
                declaration,
                active,
                workspace: workspace.into(),
            }),
            wake: self.wake.clone(),
            focus,
            model: Model {
                shown: true,
                ..Default::default()
            },
            ..Default::default()
        };
        self.request(active, Request::Read);
    }
    pub fn poll(&mut self) -> bool {
        let result = match &self.pending {
            None => return false,
            Some(pending) => pending.lock().unwrap_or_else(|e| e.into_inner()).try_recv(),
        };
        let reply = match result {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => {
                Err("The resident did not confirm the request. Refresh before continuing.".into())
            },
        };
        self.pending = None;
        self.model.busy = false;
        match reply {
            Err(reason) => {
                self.state = None;
                self.linking = None;
                self.selected = None;
                self.model = Model {
                    shown: true,
                    notice: reason,
                    ..Default::default()
                };
            },
            Ok(state) => {
                self.model.notice = state.notice.clone();
                self.model.browsing = state
                    .browsing
                    .and_then(|l| state.choices.homes.iter().position(|h| h.0 == l.home));
                self.model.choices = state
                    .choices
                    .homes
                    .iter()
                    .map(|(id, name)| {
                        let mut label = name.clone();
                        if state
                            .choices
                            .homes
                            .iter()
                            .filter(|(_, n)| n == name)
                            .count()
                            > 1
                        {
                            label.push_str(&format!(" ({})", id.0));
                        }
                        if let Some(a) = self.config.as_ref().and_then(|c| c.active)
                            && a.home == *id
                            && a.persona == state.choices.persona
                        {
                            label.push_str(" · open");
                        }
                        if state.default.home == *id {
                            label.push_str(" · default");
                        }
                        label
                    })
                    .collect();
                if let Some(data) = &state.reading {
                    let mut matches = data.facts.iter().filter(|f| {
                        self.focus
                            .as_ref()
                            .is_some_and(|id| f.reference.node.to_string() == *id)
                            && data.owners.iter().any(|o| o.domain == f.domain)
                    });
                    if self.selected.is_none() {
                        let first = matches.next();
                        if matches.next().is_none() {
                            self.selected = first.map(|f| f.reference);
                        }
                    }
                    self.selected = self
                        .selected
                        .filter(|r| data.facts.iter().any(|f| f.reference == *r));
                }
                self.state = Some(state);
                self.render();
            },
        }
        true
    }

    fn request(&mut self, browse: Option<Location>, command: Request) {
        let Some(config) = self.config.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(Arc::new(Mutex::new(rx)));
        self.model.busy = true;
        self.model.notice.clear();
        let wake = self.wake.clone();
        let persona = self.state.as_ref().map(|s| s.choices.persona);
        let result = std::thread::Builder::new()
            .name("mere-places".into())
            .spawn(move || {
                let run = || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())?;
                    runtime.block_on(async {
                        tokio::time::timeout(Duration::from_secs(25), async {
                            let mut client = Client::connect(
                                &config.endpoint,
                                AppId::new(&config.app),
                                config.declaration.clone(),
                            )
                            .await?;
                            let result = load(&mut client, &config, persona, browse, command).await;
                            let _ = client.close().await;
                            result
                        })
                        .await
                        .map_err(|_| {
                            "Mere did not confirm the request. Refresh before repeating a change."
                                .to_string()
                        })?
                    })
                };
                let _ = tx.send(run());
                if let Some(wake) = wake {
                    wake()
                }
            });
        if let Err(e) = result {
            self.pending = None;
            self.model.busy = false;
            self.model.notice = e.to_string();
        }
    }

    pub fn act(&mut self, action: Action) -> Option<Event> {
        if action == Action::Close {
            *self = Self {
                wake: self.wake.clone(),
                ..Default::default()
            };
            return Some(Event::Close);
        }
        if self.pending.is_some() || !self.visible() {
            return None;
        }
        let here = self.state.as_ref().and_then(|s| s.browsing);
        let data = self.state.as_ref().and_then(|s| s.reading.as_ref());
        match action {
            Action::Refresh => {
                self.linking = None;
                self.request(here, Request::Read);
            },
            Action::Browse(i) => {
                let choices = &self.state.as_ref()?.choices;
                let address = Location {
                    persona: choices.persona,
                    home: choices.homes.get(i)?.0,
                };
                self.selected = None;
                self.focus = None;
                self.skip = 0;
                self.model.search = Default::default();
                self.request(Some(address), Request::Read);
            },
            Action::Open => return Some(Event::Open(here?)),
            Action::Default => self.request(here, Request::Default(here?)),
            Action::Name(t) => self.model.name = t,
            Action::Create => {
                let text = self.model.name.text().trim().to_owned();
                if text.is_empty() {
                    self.model.notice = "Name the new Mere.".into();
                    return None;
                }
                self.model.name = Default::default();
                self.selected = None;
                self.focus = None;
                self.request(here, Request::Create(text));
            },
            Action::Search(t) => {
                self.model.search = t;
                self.skip = 0;
                self.render();
            },
            Action::Expand => {
                self.model.expanded = !self.model.expanded;
                self.skip = 0;
                self.render();
            },
            Action::Select(i) => {
                self.selected = Some(data?.facts.get(i)?.reference);
                self.model.expanded = false;
                self.skip = 0;
                self.render();
            },
            Action::BeginLink if self.model.can_edit => {
                let source = self.selected?;
                self.linking = Some((source, data?.clone(), self.model.current.clone()?));
                self.selected = None;
                self.model.expanded = true;
                self.skip = 0;
                self.render();
            },
            Action::CancelLink => {
                self.linking = None;
                self.render();
            },
            Action::Link if self.model.can_edit => {
                let target = self.selected?;
                let (source, seen, _) = self.linking.take()?;
                if source == target {
                    self.model.notice = "Choose a different target.".into();
                    self.render();
                    return None;
                }
                let address = Location {
                    persona: self.state.as_ref()?.choices.persona,
                    home: seen.home,
                };
                self.selected = Some(source);
                let predicate = Uuid::new_v5(
                    &Uuid::NAMESPACE_URL,
                    b"http://www.w3.org/2000/01/rdf-schema#seeAlso",
                );
                self.request(
                    Some(address),
                    Request::Submit(
                        seen,
                        Change::Assert {
                            source,
                            predicate,
                            target,
                        },
                    ),
                );
            },
            Action::Withdraw(i) => {
                let Edge::Visible(a) = data?.edges.get(i)? else {
                    return None;
                };
                if Some(a.source) != self.selected {
                    return None;
                }
                self.request(
                    here,
                    Request::Submit(data?.clone(), Change::Withdraw { assertion: a.id }),
                );
            },
            Action::More => {
                self.skip += PAGE;
                self.render();
            },
            Action::Back => {
                self.skip = self.skip.saturating_sub(PAGE);
                self.render();
            },
            _ => {},
        }
        None
    }
    pub fn label(&self, location: Location) -> Option<&str> {
        let choices = &self.state.as_ref()?.choices;
        choices.confirm(location).ok()?;
        let label = &choices.homes.iter().find(|(id, _)| *id == location.home)?.1;
        (choices.homes.iter().filter(|(_, n)| n == label).count() == 1).then_some(label.as_str())
    }

    fn render(&mut self) {
        let m = &mut self.model;
        m.rows.clear();
        m.coverage.clear();
        m.current = None;
        m.can_edit = false;
        m.prev = false;
        m.next = false;
        m.linking = self.linking.as_ref().map(|l| l.2.clone());
        let Some(reading) = self.state.as_ref().and_then(|s| s.reading.as_ref()) else {
            return;
        };
        if reading.incomplete {
            m.coverage
                .push("Some items are restricted or unavailable.".into());
        }
        for owner in &reading.owners {
            let mode = match owner.history {
                History::Local => "this device",
                History::Personal => "personal mesh",
                History::Unavailable => "unavailable",
            };
            m.coverage.push(format!("{} · {mode}", owner.domain));
        }
        let label = |i: usize| format!("{} · {}", reading.facts[i].label, reading.facts[i].domain);
        if let Some(i) = reading
            .facts
            .iter()
            .position(|f| Some(f.reference) == self.selected)
        {
            m.current = Some(label(i));
            let local = reading
                .owners
                .iter()
                .any(|owner| owner.domain == reading.facts[i].domain);
            m.can_edit = self
                .linking
                .as_ref()
                .map_or(local, |s| s.0 != reading.facts[i].reference);
        } else {
            m.expanded = true;
        }
        let mut rows = Vec::new();
        if m.expanded {
            let needle = m.search.text().to_lowercase();
            for i in 0..reading.facts.len() {
                let title = label(i);
                if title.to_lowercase().contains(&needle) {
                    rows.push(Row {
                        label: title,
                        related: Some(i),
                        withdraw: None,
                    });
                }
            }
        } else if let Some(selected) = self.selected {
            for (i, edge) in reading.edges.iter().enumerate() {
                match edge {
                    Edge::Restricted { source } if *source == selected => rows.push(Row {
                        label: "Restricted target".into(),
                        ..Default::default()
                    }),
                    Edge::Visible(a) if a.source == selected || a.target == selected => {
                        let outgoing = a.source == selected;
                        let other = if outgoing { a.target } else { a.source };
                        if let Some(j) = reading.facts.iter().position(|f| f.reference == other) {
                            rows.push(Row {
                                label: format!("{} {}", if outgoing { "→" } else { "←" }, label(j)),
                                related: Some(j),
                                withdraw: outgoing.then_some(i),
                            });
                        }
                    },
                    _ => {},
                }
            }
        }
        if rows.is_empty() {
            rows.push(Row {
                label: if m.expanded {
                    "No matching items."
                } else {
                    "No visible links."
                }
                .into(),
                ..Default::default()
            });
        }
        self.skip = self.skip.min((rows.len().saturating_sub(1) / PAGE) * PAGE);
        m.prev = self.skip > 0;
        m.next = rows.len() > self.skip + PAGE;
        m.rows = rows.into_iter().skip(self.skip).take(PAGE).collect();
    }
}

const PAGE: usize = 20;

async fn load(
    client: &mut Client,
    config: &Config,
    expected: Option<personae::PersonaId>,
    mut here: Option<Location>,
    request: Request,
) -> Answer {
    let mut choices = client.locations().await?;
    let persona = choices.persona;
    if expected.is_some_and(|e| e != persona) || config.active.is_some_and(|e| e.persona != persona)
    {
        return Err("The resident persona has changed. Reopen the original profile.".into());
    }
    let saved = book(&config.app, persona);
    let mut notice = String::new();
    match request {
        Request::Default(address) => {
            choices.confirm(address)?;
            saved.remember(Opening::New, address)?;
            notice = "Default changed for new work on this device.".into();
        },
        Request::Create(name) => {
            let home = client.create_local(name).await?;
            here = Some(Location { persona, home });
            choices = client.locations().await?;
            notice = "Created on this device. Choose Open to use it.".into();
        },
        Request::Submit(seen, change) => {
            choices.confirm(Location {
                persona,
                home: seen.home,
            })?;
            let fresh = client.read(seen.home).await?;
            if fresh.reading != seen {
                return Err("The source changed. Refresh and review the link again.".into());
            }
            match client.submit(fresh, change).await? {
                chirograph::IntentResult::Accepted => notice = "Link updated.".into(),
                _ => {
                    return Err(
                        "The link was not accepted. Refresh to check the current view.".into(),
                    );
                },
            }
        },
        Request::Read => {},
    }
    let default = saved.resolve(Opening::New, None)?;
    let preferred = here
        .or(config.active)
        .or(saved.saved(Opening::Existing(&config.workspace))?)
        .unwrap_or(default);
    let browsing = choices.confirm(preferred).ok();
    let reading = if let Some(at) = browsing {
        match client.read(at.home).await {
            Ok(view) => Some(view.reading),
            Err(reason) => {
                notice = format!("{notice} Could not load the graph: {reason}");
                None
            },
        }
    } else {
        notice = "This Mere is not available. Choose another explicitly.".into();
        None
    };
    Ok(State {
        choices,
        browsing,
        reading,
        notice,
        default,
    })
}
