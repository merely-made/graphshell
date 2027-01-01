//! The controller never edits another editor's buffer or saves it.
//! The resident correlates every request with the same two connections.
mod bridge;

use super::Config;
use crate::live::{Command, Decision, Edits, Listing, Session};
use authoring_host::{
    Budget, Host, Outcome, Rejection,
    joint::{self, Offer, Owners, Tool},
};
use mere_places::{Choice, ToolAction, Tools};
use std::{
    cell::{Cell, RefCell},
    io::Read,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use uuid::Uuid;
type Wake = Option<Arc<dyn Fn() + Send + Sync>>;
type Rx = Arc<Mutex<mpsc::Receiver<Tools>>>;

#[derive(Clone)]
pub(super) struct Run {
    answer: mpsc::Sender<ToolAction>,
    rx: Rx,
}

impl Run {
    pub(super) fn start(config: Config, path: String, wake: Wake) -> Result<Self, String> {
        let (answer, rx) = mpsc::channel();
        let (tx, read) = mpsc::channel();
        std::thread::Builder::new()
            .name("joint-review".into())
            .spawn(move || {
                let link = Link { tx, rx, wake };
                let done = match run(&config, &path, &link) {
                    Ok(summary) => summary,
                    Err(why) => format!("Stopped: {why}"),
                };
                let _ = link.present(Tools {
                    message: done,
                    finished: true,
                    ..Default::default()
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            answer,
            rx: Arc::new(Mutex::new(read)),
        })
    }

    pub(super) fn send(&self, action: ToolAction) {
        let _ = self.answer.send(action);
    }
    pub(super) fn poll(&self) -> Option<Tools> {
        match self.rx.lock().unwrap_or_else(|e|e.into_inner()).try_recv(){
            Ok(m)=>Some(m),
            Err(mpsc::TryRecvError::Empty)=>None,
            Err(_)=>Some(Tools{finished:true,message:"The review ended without confirmation. Check the receiving editors before repeating anything.".into(),..Default::default()})
        }
    }
}

struct Link {
    tx: mpsc::Sender<Tools>,
    rx: mpsc::Receiver<ToolAction>,
    wake: Wake,
}
impl Link {
    fn present(&self, model: Tools) -> Result<(), String> {
        self.tx.send(model).map_err(|_| "Review closed")?;
        if let Some(cb) = &self.wake {
            cb()
        }
        Ok(())
    }

    fn ask(&self, model: Tools) -> Result<Vec<u32>, String> {
        self.present(model)?;
        match self.rx.recv_timeout(Duration::from_secs(900)) {
            Ok(ToolAction::Confirm(ids)) => Ok(ids),
            _ => Err("Cancelled or expired".into()),
        }
    }
    fn status(&self, label: &str) -> Result<(), String> {
        self.present(Tools {
            message: label.into(),
            ..Default::default()
        })
    }
}

fn label(slot: u32, offer: &Listing) -> String {
    format!("{} · {} · {}", slot + 1, offer.app, offer.label)
}

fn bytes(path: &str) -> Result<Vec<u8>, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let limit = Budget::pure().transfer_bytes;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Choose a component file".into());
    }
    let mut buf = vec![];
    f.take(limit as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() > limit || !buf.starts_with(b"\0asm\x0d\0\x01\0") {
        return Err("Choose a Wasm component within the tool transfer budget".into());
    }
    Ok(buf)
}

fn run(config: &Config, path: &str, link: &Link) -> Result<String, String> {
    let host = Host::new().map_err(|e| e.to_string())?;
    let data = bytes(path)?;
    let id = Uuid::new_v4().to_string();
    let tool = Tool {
        host: &host,
        bytes: &data,
        budget: Budget::pure(),
        request_id: &id,
        command: "joint",
        generation: 1,
    };
    let call = tool.call()?;
    let title = format!(
        "{} · {}",
        std::path::Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy(),
        call.digest
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let mut session = runtime.block_on(Session::connect(
        &config.endpoint,
        &config.app,
        config.declaration.clone(),
        title.clone(),
    ))?;
    let list = runtime.block_on(session.offers())?;
    if list.len() < 2 {
        return Err("Two one-use offers are needed. Select material in each receiving editor and share it on this device.".into());
    }
    let selected=link.ask(Tools{
        message:format!("{title}\nChoose two or more local selections. Each editor must release its selection for review."),
        next:Some("Request selected drafts".into()),
        choices:list.iter().enumerate().map(|(i,item)|Choice{id:i as u32, label:label(i as u32,item),picked:false}).collect(),
        ..Default::default()
    })?;
    if selected.len() < 2 {
        return Err("Choose at least two offers".into());
    }
    let mut offers = vec![];
    let mut names = vec![];
    let mut preview = vec![];
    for (i, slot) in selected.iter().enumerate() {
        let item = list.get(*slot as usize).ok_or("Invalid draft selection")?;
        let name = label(i as u32, item);
        link.status(&format!("Waiting for {name} to release this selection…"))?;
        let value = runtime.block_on(session.read(item.id))?;
        preview.push(format!("{name}\n{}", bridge::show(&value)));
        offers.push(bridge::offer(item.id, name.clone(), value));
        names.push(name)
    }
    let mut owners = Editors {
        reviewing: true,
        runtime,
        session: RefCell::new(session),
    };
    let review = tool.joint(&owners, offers, |_, _| {
        if link
            .ask(Tools {
                message: format!(
                    "{title}\nThis instance can combine any of these inputs in any proposal.\n{}",
                    preview.join("\n\n")
                ),
                next: Some("Allow together this time".into()),
                ..Default::default()
            })
            .is_err()
        {
            return false;
        }
        link.status("Running the component with the reviewed selections…")
            .is_ok()
    })?;
    owners.reviewing = false;
    let choices = review
        .steps()
        .iter()
        .map(|step| {
            let slot = step.slot;
            let mut label = names[slot as usize].clone();
            if !step.requires.is_empty() {
                label.push_str(&format!(
                    " · requires {}",
                    step.requires
                        .iter()
                        .map(|s| (s + 1).to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            }
            let proposal = review.proposal(slot).ok_or("Missing reviewed proposal")?;
            label.push_str(&format!("\n{}", bridge::describe(&proposal.edits)));
            Ok::<_, String>(Choice {
                id: slot,
                label,
                picked: true,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut model=Tools{apply:true,message:"Review the proposed changes together. Each selected editor will confirm its own changes. Saving stays separate.".into(), choices,next:Some("Ask editors to confirm".into()),..Default::default()};
    let accepted = loop {
        let selected = link.ask(model.clone())?;
        match review.selection(&selected) {
            Ok(_) if !selected.is_empty() => break selected,
            Ok(_) => return Ok("Nothing selected.".into()),
            Err(why) => {
                model.message = why;
                for row in &mut model.choices {
                    row.picked = selected.contains(&row.id);
                }
            },
        }
    };
    link.present(Tools {
        committing: true,
        message: "Waiting for editor confirmations and checking every selected draft…".into(),
        ..Default::default()
    })?;
    let reports = review.run(&accepted, &mut owners)?;
    Ok(reports
        .into_iter()
        .map(|r| {
            let status = match r.outcome {
                Outcome::Applied(()) => "Changed in the draft. Save separately.".to_string(),
                Outcome::Submitted => {
                    "Confirmation missing. Check the draft before repeating.".into()
                },
                Outcome::Refused(why) => format!("Declined: {why}"),
                Outcome::Stale => "Draft or access changed.".into(),
                Outcome::Unattempted if !r.selected => "Skipped by choice.".into(),
                _ => "Not attempted.".into(),
            };
            format!("{}: {status}", names[r.slot as usize])
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

struct Editors {
    reviewing: bool,
    runtime: tokio::runtime::Runtime,
    session: RefCell<Session>,
}
struct Proposal {
    id: Uuid,
    edits: Edits,
    approved: Cell<bool>,
}
impl Editors {
    fn ask(&self, p: &Proposal, c: Command) -> Result<Decision, String> {
        self.runtime
            .block_on(self.session.borrow_mut().ask(p.id, c))
    }
}
impl Owners for Editors {
    type Target = Uuid;
    type Proposal = Proposal;
    type Receipt = ();
    type Value = ();
    fn admit(&self, _: &joint::Call, offers: &[Offer<Uuid>]) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for offer in offers {
            let id = *offer.target();
            if !ids.insert(id) || !self.runtime.block_on(self.session.borrow_mut().ready(id)) {
                return Err("A draft changed, expired or was offered twice".into());
            }
        }
        Ok(())
    }
    fn lower(
        &self,
        _: &joint::Call,
        id: Uuid,
        ops: joint::wire::Edits,
    ) -> Result<Proposal, String> {
        Ok(Proposal {
            id,
            edits: bridge::lower(ops)?,
            approved: Cell::new(false),
        })
    }
    fn check(&self, p: &Proposal) -> Result<(), Rejection<String>> {
        if self.reviewing {
            return self
                .runtime
                .block_on(self.session.borrow_mut().ready(p.id))
                .then_some(())
                .ok_or(Rejection::Stale);
        }
        let yes = |cmd| match self.ask(p, cmd) {
            Ok(Decision::Yes) => Ok(()),
            Ok(Decision::Stale) => Err(Rejection::Stale),
            Ok(Decision::Refused(why) | Decision::Unknown(why)) | Err(why) => {
                Err(Rejection::Refused(why))
            },
            _ => Err(Rejection::Refused("Missing owner confirmation".into())),
        };
        if !p.approved.get() {
            yes(Command::Review(p.edits.clone()))?;
            p.approved.set(true);
        }
        yes(Command::Check)
    }
    fn resolve(&self, _: &Proposal, _: &(), _: u32) -> Option<joint::Output<()>> {
        None
    }
    fn submit(&mut self, p: joint::Submission<'_, Proposal>, _: &[()]) -> Outcome<(), String> {
        match self.ask(p.proposal(), Command::Apply) {
            Ok(Decision::Applied) => Outcome::Applied(()),
            Ok(Decision::Stale) => Outcome::Stale,
            Ok(Decision::Refused(why)) => Outcome::Refused(why),
            _ => Outcome::Submitted,
        }
    }
}
impl super::Panel {
    pub(super) fn tool(&mut self, action: ToolAction) {
        let model = &mut self.model.tools;
        if model.as_ref().is_some_and(|m| m.committing) {
            return;
        }
        match action {
            ToolAction::Show if model.is_none() && !self.model.invited => {
                *model = Some(Tools {
                    editing: true,
                    ..Default::default()
                })
            },
            ToolAction::Dismiss => {
                *model = None;
                self.run = None;
            },
            ToolAction::Path(text) => {
                if let Some(m) = model.as_mut().filter(|m| m.editing) {
                    m.path = text;
                }
            },
            ToolAction::Load => {
                let Some(m) = model.as_mut().filter(|m| m.editing) else {
                    return;
                };
                let Some(cfg) = self.config.clone() else {
                    return;
                };
                match Run::start(cfg, m.path.text().trim().to_owned(), self.wake.clone()) {
                    Ok(run) => {
                        self.run = Some(run);
                        *m = Tools {
                            message: "Looking for one-use offers on this device…".into(),
                            ..Default::default()
                        };
                    },
                    Err(why) => m.message = why,
                }
            },
            ToolAction::Toggle(id) => {
                if let Some(row) = model
                    .iter_mut()
                    .flat_map(|m| &mut m.choices)
                    .find(|c| c.id == id)
                {
                    row.picked = !row.picked
                }
            },
            ToolAction::Confirm(ids) => {
                if let (Some(run), Some(m)) = (&self.run, model.as_mut())
                    && m.next.is_some()
                    && m.choices
                        .iter()
                        .filter(|c| c.picked)
                        .map(|c| c.id)
                        .eq(ids.iter().copied())
                {
                    m.committing = m.apply;
                    m.next = None;
                    m.choices.clear();
                    m.message = "Waiting for confirmation…".into();
                    run.send(ToolAction::Confirm(ids))
                }
            },
            _ => {},
        }
    }

    pub(super) fn poll_tools(&mut self) -> bool {
        let mut changed = false;
        while let Some(m) = self.run.as_ref().and_then(Run::poll) {
            if m.finished {
                self.run = None
            }
            self.model.tools = Some(m);
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests;
