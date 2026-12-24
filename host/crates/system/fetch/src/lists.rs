use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::path::Path;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use std::{io, thread};

pub use filter_lists::{Blocked, Hit, ListFacts, ListFilter, PageReport, Purpose};
use filter_lists::{ListText, Rules};
use futures_util::future::{self, Either};
use tokio::sync::mpsc;

use super::Stores;

mod read;
mod shelf;

use read::{Reader, Reading};
use shelf::Shelf;

const RETRY: Duration = Duration::from_mins(10);
const SHORTEST: Duration = Duration::from_hours(1);
const USUAL: Duration = Duration::from_hours(5 * 24);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WantedList {
    pub address: String,
    pub name: String,
    pub purpose: Purpose,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Updates {
    Never,
    OnlyNew,
    #[default]
    WhenDue,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListState {
    pub address: String,
    pub facts: ListFacts,
    pub bytes: u64,
    pub checked: Option<SystemTime>,
    pub failed: Option<String>,
}

pub struct FilterLists {
    filter: Arc<ListFilter>,
    shown: Arc<Shown>,
    orders: mpsc::UnboundedSender<Order>,
}

struct Shown {
    states: Mutex<Vec<ListState>>,
    checking: AtomicBool,
    changed: Box<dyn Fn() + Send + Sync>,
}

enum Order {
    Want(Vec<WantedList>, Updates),
    CheckNow,
}

impl FilterLists {
    pub fn open(
        folder: &Path,
        stores: &Stores,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let filter = Arc::new(ListFilter::default());
        let shown = Arc::new(Shown {
            states: Mutex::default(),
            checking: AtomicBool::new(false),
            changed: Box::new(changed),
        });
        let keeper = Keeper {
            shelf: Shelf::open(folder)?,
            reader: Reader::new(stores),
            filter: filter.clone(),
            shown: shown.clone(),
            wanted: Vec::new(),
            updates: Updates::Never,
            missed: HashMap::new(),
            asked: HashSet::new(),
            started: false,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (orders, received) = mpsc::unbounded_channel();
        thread::Builder::new()
            .name("filter-lists".into())
            .spawn(move || runtime.block_on(keeper.serve(received)))?;
        filter.await_rules();
        Ok(Self {
            filter,
            shown,
            orders,
        })
    }

    pub fn filter(&self) -> &Arc<ListFilter> {
        &self.filter
    }

    pub fn want(&self, lists: Vec<WantedList>, updates: Updates) {
        let _ = self.orders.send(Order::Want(lists, updates));
    }

    pub fn check_now(&self) {
        let _ = self.orders.send(Order::CheckNow);
    }

    pub fn states(&self) -> Vec<ListState> {
        self.shown.states().clone()
    }

    pub fn is_checking(&self) -> bool {
        self.shown.checking.load(Ordering::Relaxed)
    }
}

impl Shown {
    fn states(&self) -> MutexGuard<'_, Vec<ListState>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Vec<ListState>)) {
        change(&mut self.states());
        (self.changed)();
    }

    fn set_checking(&self, checking: bool) {
        if self.checking.swap(checking, Ordering::Relaxed) != checking {
            (self.changed)();
        }
    }
}

struct Keeper {
    shelf: Shelf,
    reader: Reader,
    filter: Arc<ListFilter>,
    shown: Arc<Shown>,
    wanted: Vec<WantedList>,
    updates: Updates,
    missed: HashMap<String, SystemTime>,
    asked: HashSet<String>,
    started: bool,
}

impl Keeper {
    async fn serve(mut self, mut orders: mpsc::UnboundedReceiver<Order>) {
        loop {
            let order = {
                let next = pin!(orders.recv());
                let work = pin!(self.keep_up());
                match future::select(next, work).await {
                    Either::Left((order, _)) => order,
                    Either::Right((never, _)) => match never {},
                }
            };
            self.shown.set_checking(false);
            match order {
                Some(Order::Want(lists, updates)) => self.want(lists, updates),
                Some(Order::CheckNow) => {
                    let all = self.wanted.iter().map(|list| list.address.clone());
                    self.asked = all.collect();
                },
                None => return,
            }
        }
    }

    fn want(&mut self, lists: Vec<WantedList>, updates: Updates) {
        self.updates = updates;
        if self.started && lists == self.wanted {
            return;
        }
        self.wanted = lists;
        let wanted = |address: &str| self.wanted.iter().any(|list| list.address == address);
        self.missed.retain(|address, _| wanted(address));
        if !self.started {
            self.started = true;
            self.shelf.keep_only(wanted);
        }
        self.compile();
    }

    fn compile(&self) {
        let texts: Vec<ListText> = self
            .wanted
            .iter()
            .map(|list| ListText {
                name: list.name.clone(),
                text: self.shelf.text(&list.address).unwrap_or_default(),
                purpose: list.purpose,
            })
            .collect();
        let (rules, facts) = Rules::compile(&texts);
        self.filter.replace_rules(rules);
        self.shown.change(|states| {
            let before = std::mem::take(states);
            let failed = |address: &str| {
                let known = before.iter().find(|state| state.address == address)?;
                known.failed.clone()
            };
            let described = self.wanted.iter().zip(texts).zip(facts);
            states.extend(described.map(|((list, text), facts)| ListState {
                address: list.address.clone(),
                facts,
                bytes: text.text.len() as u64,
                checked: self.shelf.checked(&list.address),
                failed: failed(&list.address),
            }));
        });
    }

    async fn keep_up(&mut self) -> Infallible {
        loop {
            let now = SystemTime::now();
            let waits: Vec<Option<Duration>> = self
                .wanted
                .iter()
                .map(|list| self.wait(list, now))
                .collect();
            match waits.iter().flatten().min() {
                None => future::pending().await,
                Some(wait) if !wait.is_zero() => tokio::time::sleep((*wait).min(SHORTEST)).await,
                Some(_) => {
                    let due = |(list, wait): (&WantedList, &Option<Duration>)| {
                        wait.is_some_and(|wait| wait.is_zero())
                            .then(|| list.address.clone())
                    };
                    let due: Vec<String> = self.wanted.iter().zip(&waits).filter_map(due).collect();
                    self.shown.set_checking(true);
                    for address in due {
                        self.check(&address).await;
                    }
                    self.shown.set_checking(false);
                },
            }
        }
    }

    fn wait(&self, list: &WantedList, now: SystemTime) -> Option<Duration> {
        if self.updates == Updates::Never {
            return None;
        }
        if self.asked.contains(&list.address) {
            return Some(Duration::ZERO);
        }
        let until = |from: SystemTime, pause: Duration| match now.duration_since(from) {
            Ok(passed) => pause.saturating_sub(passed),
            Err(_) => Duration::ZERO,
        };
        let missed = self.missed.get(&list.address);
        let retry = missed.map_or(Duration::ZERO, |missed| until(*missed, RETRY));
        let Some(checked) = self.shelf.checked(&list.address) else {
            return Some(retry);
        };
        let states = self.shown.states();
        let expires = states
            .iter()
            .find(|state| state.address == list.address)
            .and_then(|state| state.facts.expires)
            .map_or(USUAL, |expires| expires.max(SHORTEST));
        (self.updates == Updates::WhenDue).then(|| until(checked, expires).max(retry))
    }

    async fn check(&mut self, address: &str) {
        let now = SystemTime::now();
        let read = self
            .reader
            .read(address, self.shelf.held(address))
            .await
            .and_then(|reading| {
                let kept = match &reading {
                    Reading::Same => self.shelf.note_checked(address, now),
                    Reading::New(fresh) => self.shelf.keep(address, fresh, now),
                };
                kept.map(|()| reading)
                    .map_err(|error| format!("the list couldn't be saved: {error}"))
            });
        let failed = match read {
            Ok(Reading::New(_)) => {
                self.missed.remove(address);
                self.compile();
                None
            },
            Ok(Reading::Same) => {
                self.missed.remove(address);
                None
            },
            Err(why) => {
                tracing::warn!(%address, %why, "filter list not updated");
                self.missed.insert(address.to_owned(), now);
                Some(why)
            },
        };
        self.asked.remove(address);
        let checked = self.shelf.checked(address);
        self.shown.change(|states| {
            if let Some(state) = states.iter_mut().find(|state| state.address == address) {
                state.checked = checked;
                state.failed = failed;
            }
        });
    }
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod tests;
