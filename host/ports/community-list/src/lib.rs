#![forbid(unsafe_code)]
//! Keeps the communities a person belongs to on one list, for every
//! application of theirs that opens one.

#[cfg(test)]
mod tests;

use armillary::{ActorHandle, Emitter, Wake, spawn_named};
use community_records::{
    Belonging, Chosen, Communities, Community, DOMAIN, Moot, Place, Seen, Standing, VOCABULARY,
    listed,
};
use domain_store::{DomainUse, Kept, OtherDevices, RecordMere};
use mere_records::keyed::Records;
use ostiary::declaration::AppDeclaration;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub use community_records as records;

const FILE: &str = "communities.json";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Event {
    Joined,
    Open,
    Left,
    Forgotten,
}

/// Something this device learned about a community, kept until Djinn has it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Note {
    pub event: Event,
    pub persona: String,
    pub moot: Moot,
    pub at_ms: u64,
    pub found: Option<Found>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Found {
    pub founder: Option<[u8; 32]>,
    /// None where the application has not read it. What the list has stays.
    pub name: Option<String>,
    pub standing: Standing,
    pub place: Option<Place>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub belonging: Belonging,
    pub here: bool,
}

pub enum Report {
    Listed(Vec<Listed>),
    Waiting(String),
}

#[derive(Default, Deserialize, Serialize)]
struct Held {
    #[serde(default)]
    waiting: Vec<Note>,
    /// Communities this device has listed. One taken off the list elsewhere
    /// is not put back because it is still open here.
    #[serde(default)]
    listed: BTreeSet<Moot>,
}

pub fn persona_of(root: &[u8; 32]) -> String {
    personae::PersonaId::for_master(root).as_uuid().to_string()
}

/// What an application attaches with. Its declaration must cover the
/// `mere/communities` route.
pub fn used(app: &'static str, declaration: AppDeclaration) -> DomainUse<Communities> {
    DomainUse {
        app,
        declaration,
        domain: DOMAIN,
        title: "Communities",
        vocabulary: VOCABULARY,
        rules: Communities,
    }
}

impl Note {
    pub fn says_the_same(&self, other: &Self) -> bool {
        let at_ms = self.at_ms;
        *self
            == Self {
                at_ms,
                ..other.clone()
            }
    }

    fn apply(&self, records: &mut Records, listed_here: &BTreeSet<Moot>) -> Result<(), String> {
        if self.event == Event::Forgotten {
            community_records::forget(self.moot, records);
            return Ok(());
        }
        let held = listed(records)?
            .into_iter()
            .find(|one| one.moot == self.moot);
        let known = held.is_some() || listed_here.contains(&self.moot);
        let mut belonging = match (held, &self.found) {
            (Some(held), _) => held,
            (None, Some(found)) if self.event == Event::Joined || !known => Belonging {
                moot: self.moot,
                community: Community {
                    founder: found.founder,
                    chosen: Chosen::Joined,
                    at_ms: self.at_ms,
                },
                seen: None,
                place: None,
            },
            _ => return Ok(()),
        };
        let chosen = match self.event {
            Event::Joined => Some(Chosen::Joined),
            Event::Left => Some(Chosen::Left),
            Event::Open | Event::Forgotten => None,
        };
        if let Some(chosen) = chosen
            && self.at_ms >= belonging.community.at_ms
        {
            (belonging.community.chosen, belonging.community.at_ms) = (chosen, self.at_ms);
        }
        if let Some(found) = &self.found {
            let founder = &mut belonging.community.founder;
            *founder = founder.or(found.founder);
            let held = belonging.seen.as_ref().map(|seen| seen.name.clone());
            let read = belonging.seen.as_ref().map(|seen| seen.standing);
            let now = Seen {
                name: found
                    .name
                    .as_deref()
                    .map(|title| name(title, self.moot))
                    .or(held)
                    .unwrap_or_else(|| name("", self.moot)),
                standing: match (found.standing, read) {
                    (Standing::Member { access: None }, Some(Standing::Member { access })) => {
                        Standing::Member { access }
                    },
                    (now, _) => now,
                },
                roles: Vec::new(),
                at_ms: self.at_ms,
            };
            let newer = belonging.seen.as_ref().is_none_or(|seen| {
                let at_ms = seen.at_ms;
                at_ms < now.at_ms
                    && *seen
                        != Seen {
                            at_ms,
                            ..now.clone()
                        }
            });
            if newer {
                belonging.seen = Some(now);
            }
            belonging.place = found.place.clone().or(belonging.place);
        }
        belonging.put(records)
    }
}

/// A community's name as one line, or a name made from its id.
pub fn name(title: &str, moot: Moot) -> String {
    let line = title.split(char::is_control).collect::<Vec<_>>().join(" ");
    let mut end = line.len().min(200);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    match line[..end].trim() {
        "" => {
            let id: String = moot.0[..4]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!("Place {id}")
        },
        line => line.into(),
    }
}

pub struct Keeper {
    pub notes: ActorHandle<Note>,
    pub reports: Receiver<Report>,
}

type Here = Box<dyn FnMut() -> BTreeSet<Moot> + Send>;

struct Work<M, F> {
    path: PathBuf,
    here: Here,
    open: F,
    kept: Option<(Kept<M, Communities>, String)>,
    held: Held,
    shown: Option<Vec<Listed>>,
    problem: Option<String>,
}

impl Keeper {
    /// `open` joins the shared list and names the persona it is for, and
    /// `here` says which communities are open on this device.
    pub fn start<M: RecordMere + 'static>(
        data_root: &Path,
        open: impl FnMut() -> Result<(M, String), String> + Send + 'static,
        here: impl FnMut() -> BTreeSet<Moot> + Send + 'static,
        every: Duration,
        wake: Wake,
    ) -> Result<Self, String> {
        let path = data_root.join(FILE);
        let held = match std::fs::read(&path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|error| format!("{FILE}: {error}"))?
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Held::default(),
            Err(error) => return Err(format!("{FILE}: {error}")),
        };
        let mut work = Work {
            path,
            here: Box::new(here),
            open,
            kept: None,
            held,
            shown: None,
            problem: None,
        };
        let (notes, reports) = spawn_named("communities", wake, move |notes, out| {
            work.run(&notes, every, &out);
        });
        Ok(Self { notes, reports })
    }
}

impl<M: RecordMere, F: FnMut() -> Result<(M, String), String>> Work<M, F> {
    fn run(&mut self, notes: &Receiver<Note>, every: Duration, out: &Emitter<Report>) {
        loop {
            let first = match notes.recv_timeout(every) {
                Ok(note) => Some(note),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let ended = first.map_or(Ok(()), |first| self.wait(first, notes));
            match ended.and_then(|()| self.turn(out)) {
                Ok(()) => self.problem = None,
                Err(reason) if self.problem.as_ref() == Some(&reason) => {},
                Err(reason) => {
                    out.emit(Report::Waiting(reason.clone()));
                    self.problem = Some(reason);
                },
            }
        }
    }

    fn wait(&mut self, first: Note, notes: &Receiver<Note>) -> Result<(), String> {
        for note in std::iter::once(first).chain(notes.try_iter()) {
            let open = note.event == Event::Open;
            self.held
                .waiting
                .retain(|held| !(open && held.event == Event::Open && held.moot == note.moot));
            self.held.waiting.push(note);
        }
        self.keep()
    }

    fn keep(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.held).map_err(|error| error.to_string())?;
        let next = self.path.with_extension("json.tmp");
        std::fs::write(&next, bytes)
            .and_then(|()| std::fs::rename(&next, &self.path))
            .map_err(|error| format!("{FILE}: {error}"))
    }

    fn turn(&mut self, out: &Emitter<Report>) -> Result<(), String> {
        if self.kept.is_none() {
            let (mere, persona) = (self.open)()?;
            self.kept = Some((Kept::open(mere, Communities, None)?, persona));
        }
        let Some((kept, persona)) = &self.kept else {
            return Ok(());
        };
        if kept.waiting()? {
            kept.admit(&mut || Ok(()))?;
        }
        let listed_here = &self.held.listed;
        let ours = |note: &&Note| note.persona == *persona;
        kept.save(|records| {
            let mut waiting = self.held.waiting.iter().filter(ours);
            waiting.try_for_each(|note| note.apply(records, listed_here))
        })?;
        let all = listed(&kept.shown())?;
        let before = (self.held.waiting.len(), self.held.listed.len());
        self.held.waiting.retain(|note| note.persona != *persona);
        self.held.listed.extend(all.iter().map(|one| one.moot));
        let here = (self.here)();
        let all: Vec<Listed> = all
            .into_iter()
            .map(|belonging| Listed {
                here: here.contains(&belonging.moot),
                belonging,
            })
            .collect();
        if before != (self.held.waiting.len(), self.held.listed.len()) {
            self.keep()?;
        }
        if self.shown.as_ref() != Some(&all) {
            out.emit(Report::Listed(all.clone()));
            self.shown = Some(all);
        }
        Ok(())
    }
}

impl Listed {
    pub fn name(&self) -> String {
        let seen = self.belonging.seen.as_ref();
        seen.map_or_else(|| name("", self.belonging.moot), |seen| seen.name.clone())
    }

    /// One the person is still in and has open here stays listed.
    pub fn may_be_forgotten(&self) -> bool {
        self.belonging.community.chosen == Chosen::Left || !self.here
    }
}
