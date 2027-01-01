//! Application binding for the shared picker. Browsing does not switch
//! the owner's working store. Only Event::Open asks it to admit a change.
mod access;
mod combined;
mod joint;
mod rows;
use crate::choices::{Choices, Opening};
pub use crate::choices::{Location, book};
use crate::client::Client;
use crate::common::{Change, History, Reading};
use mere_places::Row;
pub use mere_places::shared;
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
    together: Vec<Location>,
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
    Inspect(Location, Reference),
    Submit(Reading, Change),
}
type Answer = Result<State, String>;
type Pending = Arc<Mutex<mpsc::Receiver<Answer>>>;

#[derive(Default, Clone)]
pub struct Panel {
    reader: Option<access::Lease>,
    run: Option<joint::Run>,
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
                together: vec![],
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
        if self.poll_access() {
            return true;
        }
        if self.poll_tools() {
            return true;
        }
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
                    notice: if reason.starts_with("transport failed:") {
                        "Djinn is unavailable. Your current workspace is unchanged. Refresh when connected.".into()
                    } else {
                        reason
                    },
                    ..Default::default()
                };
            },
            Ok(state) => {
                self.model.together = self
                    .config
                    .iter()
                    .flat_map(|c| c.together.iter())
                    .filter_map(|l| state.choices.homes.iter().position(|h| h.0 == l.home))
                    .collect();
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
        if self.reader.is_some()
            && !matches!(
                action,
                Action::Close
                    | Action::More
                    | Action::Back
                    | Action::Search(_)
                    | Action::Select(_)
                    | Action::Expand
                    | Action::Inspect
                    | Action::EndRead
            )
        {
            return None;
        }
        if self.visible()
            && self.pending.is_none()
            && let Action::Tool(a) = action
        {
            self.tool(a);
            return None;
        }
        if self.model.tools.is_some() {
            return None;
        }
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
            Action::Other if self.model.other_domains => {
                self.request_access(here?);
            },
            Action::EndRead if self.reader.is_some() => {
                self.end_read("Temporary access closed.".into());
                self.request(here, Request::Read)
            },
            Action::Refresh => {
                self.linking = None;
                self.request(here, Request::Read);
            },
            Action::Browse(i) => {
                self.config.as_mut()?.together.clear();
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
            Action::Together(i) => self.combine(i),
            Action::Open
            | Action::Default
            | Action::BeginLink
            | Action::Withdraw(_)
            | Action::Link
                if !self.model.together.is_empty() =>
            {
                return None;
            },
            Action::Open => return Some(Event::Open(here?)),
            Action::Default => self.request(here, Request::Default(here?)),
            Action::Name(t) => self.model.name = t,
            Action::Create => {
                self.config.as_mut()?.together.clear();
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
            Action::Inspect if self.model.together.is_empty() => {
                let selected = self.selected?;
                if let Some(reader) = &self.reader {
                    let _ = reader.1.try_send(selected);
                } else {
                    self.request(here, Request::Inspect(here?, selected));
                }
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
        Request::Inspect(location, item) => {
            choices.confirm(location)?;
            client.inspect(location.home, item, false).await?;
            notice = "Opened the owner's viewer. Access here is unchanged.".into();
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
            Ok(view) => {
                let mut reading = view.reading;
                combined::collect(client, &mut reading, &choices, &config.together).await?;
                Some(reading)
            },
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
