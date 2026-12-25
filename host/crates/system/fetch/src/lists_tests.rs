use std::sync::mpsc::{self, Receiver};

use mockito::{Mock, Server, ServerGuard};
use tempfile::TempDir;

use super::*;
use crate::{Fetch as _, FetchError, NetFetch, session_stores};

const LONG: Duration = Duration::from_secs(20);

struct Held {
    lists: FilterLists,
    changed: Receiver<()>,
}

impl Held {
    fn open(folder: &TempDir) -> Self {
        let (tell, changed) = mpsc::channel();
        let tell = Mutex::new(tell);
        let lists = FilterLists::open(folder.path(), session_stores(), move || {
            let _ = tell.lock().unwrap().send(());
        })
        .unwrap();
        Self { lists, changed }
    }

    fn wait(&self, ready: impl Fn(&[ListState]) -> bool) -> Vec<ListState> {
        loop {
            let states = self.lists.states();
            if ready(&states) && !self.lists.is_checking() {
                return states;
            }
            self.changed.recv_timeout(LONG).expect("no change came");
        }
    }

    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let stores = Stores {
            filter: self.lists.filter().clone(),
            ..Stores::in_memory()
        };
        let fetch = NetFetch::new(&stores).unwrap();
        fetch.read_all(url, None, 1024).map(|body| body.bytes)
    }
}

fn wanted(server: &ServerGuard, path: &str) -> WantedList {
    WantedList {
        address: format!("{}{path}", server.url()),
        name: path.to_owned(),
        purpose: Purpose::Badware,
    }
}

fn served(server: &mut ServerGuard, path: &str, text: &str, times: usize) -> Mock {
    server
        .mock("GET", path)
        .match_header("if-none-match", mockito::Matcher::Missing)
        .with_header("etag", "\"one\"")
        .with_body(text)
        .expect(times)
        .create()
}

fn refused(answer: &Result<Vec<u8>, FetchError>) -> bool {
    matches!(answer, Err(FetchError::Refused(_)))
}

fn age(folder: &TempDir, checked: u64) {
    let index = folder.path().join("index.json");
    let mut read: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    for held in read["lists"].as_object_mut().unwrap().values_mut() {
        held["checked"] = checked.into();
    }
    std::fs::write(index, read.to_string()).unwrap();
}

#[test]
fn a_list_is_downloaded_once_and_works_after_a_restart() {
    let mut server = Server::new();
    let list = served(&mut server, "/bad.txt", "! Title: Bad\n/harm^\n", 1);
    let page = server.mock("GET", "/harm/a").expect(0).create();
    let harm = format!("{}/harm/a", server.url());
    let folder = tempfile::tempdir().unwrap();

    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    let states = held.wait(|states| states.iter().any(|state| state.checked.is_some()));
    assert_eq!(states[0].facts.title.as_deref(), Some("Bad"));
    assert_eq!(states[0].facts.rules, 1);
    assert_eq!(states[0].failed, None);
    assert!(refused(&held.get(&harm)));
    drop(held);

    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    assert!(refused(&held.get(&harm)));
    let states = held.wait(|states| !states.is_empty());
    assert_eq!(states[0].bytes, 20);
    list.assert();
    page.assert();
}

#[test]
fn an_old_list_is_checked_and_an_unchanged_one_stays() {
    let mut server = Server::new();
    served(&mut server, "/bad.txt", "/harm^\n", 1);
    let same = server
        .mock("GET", "/bad.txt")
        .match_header("if-none-match", "\"one\"")
        .with_status(304)
        .expect(1)
        .create();
    let folder = tempfile::tempdir().unwrap();
    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    held.wait(|states| states.iter().any(|state| state.checked.is_some()));
    drop(held);

    let old = 1_000_000_000;
    age(&folder, old);
    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::OnlyNew);
    let first = held.wait(|states| !states.is_empty());
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(old);
    assert_eq!(first[0].checked, Some(long_ago));
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    held.wait(|states| states[0].checked > Some(long_ago));
    assert!(refused(&held.get(&format!("{}/harm/a", server.url()))));
    same.assert();
}

#[test]
fn a_failed_check_keeps_the_older_text_and_says_why() {
    let mut server = Server::new();
    let good = served(&mut server, "/bad.txt", "/harm^\n", 1);
    let folder = tempfile::tempdir().unwrap();
    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    held.wait(|states| states.iter().any(|state| state.checked.is_some()));
    good.remove();
    for (body, status, why) in [
        (
            "<!DOCTYPE html><p>Sign in",
            200,
            "there is no filter list at this address",
        ),
        ("", 200, "there is no filter list at this address"),
        ("gone", 410, "the site answered with HTTP 410"),
    ] {
        let bad = server
            .mock("GET", "/bad.txt")
            .with_status(status)
            .with_body(body)
            .create();
        held.lists.check_now();
        let states = held.wait(|states| states[0].failed.as_deref() == Some(why));
        assert_eq!(states[0].facts.rules, 1);
        bad.remove();
    }
    assert!(refused(&held.get(&format!("{}/harm/a", server.url()))));
}

#[test]
fn a_list_brings_its_sublists() {
    let mut server = Server::new();
    let main = "!#include more/two.txt\n!#include ../outside.txt\n/harm-one^\n";
    let main = served(&mut server, "/lists/one.txt", main, 2);
    let two = served(
        &mut server,
        "/lists/more/two.txt",
        "!#include three.txt\n/harm-two^\n",
        2,
    );
    let three = served(&mut server, "/lists/more/three.txt", "/harm-three^\n", 2);
    let outside = server.mock("GET", "/outside.txt").expect(0).create();
    let folder = tempfile::tempdir().unwrap();
    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/lists/one.txt")], Updates::WhenDue);
    let states = held.wait(|states| states.iter().any(|state| state.checked.is_some()));
    assert_eq!(states[0].facts.rules, 3);
    for place in ["harm-one", "harm-two", "harm-three"] {
        assert!(
            refused(&held.get(&format!("{}/{place}/a", server.url()))),
            "{place}"
        );
    }
    let before = states[0].checked;
    std::thread::sleep(Duration::from_millis(1100));
    held.lists.check_now();
    held.wait(|states| states[0].checked > before);
    for mock in [main, two, three, outside] {
        mock.assert();
    }
}

#[test]
fn turning_a_list_off_counts_at_once_and_its_file_goes_later() {
    let mut server = Server::new();
    let list = served(&mut server, "/bad.txt", "/harm^\n", 1);
    let page = server.mock("GET", "/harm/a").with_body("page").expect(2);
    let page = page.create();
    let harm = format!("{}/harm/a", server.url());
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("1.txt");
    let held = Held::open(&folder);
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    held.wait(|states| states.iter().any(|state| state.checked.is_some()));
    held.lists.want(Vec::new(), Updates::WhenDue);
    held.wait(<[ListState]>::is_empty);
    assert_eq!(held.get(&harm).unwrap(), b"page");
    assert!(file.is_file());
    held.lists
        .want(vec![wanted(&server, "/bad.txt")], Updates::WhenDue);
    held.wait(|states| states.iter().any(|state| state.checked.is_some()));
    assert!(refused(&held.get(&harm)));
    drop(held);
    let held = Held::open(&folder);
    held.lists.want(Vec::new(), Updates::WhenDue);
    assert_eq!(held.get(&harm).unwrap(), b"page");
    assert!(!file.exists());
    list.assert();
    page.assert();
}

#[test]
fn a_list_that_was_never_read_is_tried_again_after_a_pause() {
    let folder = tempfile::tempdir().unwrap();
    let mut keeper = keeper(&folder);
    let list = WantedList {
        address: "https://lists.example/a.txt".to_owned(),
        name: "a".to_owned(),
        purpose: Purpose::Content,
    };
    let now = SystemTime::now();
    assert_eq!(keeper.wait(&list, now), Some(Duration::ZERO));
    keeper.missed.insert(list.address.clone(), now);
    assert_eq!(keeper.wait(&list, now), Some(RETRY));
    assert_eq!(keeper.wait(&list, now + RETRY), Some(Duration::ZERO));
    keeper.asked.insert(list.address.clone());
    assert_eq!(keeper.wait(&list, now), Some(Duration::ZERO));
}

#[test]
fn a_list_is_checked_when_it_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let mut keeper = keeper(&folder);
    let list = |days: &str| WantedList {
        address: format!("https://lists.example/{days}.txt"),
        name: days.to_owned(),
        purpose: Purpose::Content,
    };
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
    let lists: Vec<WantedList> = ["none", "1 hours", "12 hours", "2 days"].map(list).into();
    for wanted in &lists {
        let fresh = read::Fresh {
            text: format!("! Expires: {}\n/a^\n", wanted.name),
            etag: None,
            last_modified: None,
        };
        keeper.shelf.keep(&wanted.address, &fresh, now).unwrap();
    }
    keeper.want(lists.clone(), Updates::WhenDue);
    let hours = |number| Some(Duration::from_hours(number));
    let waits: Vec<_> = lists.iter().map(|list| keeper.wait(list, now)).collect();
    assert_eq!(waits, [hours(120), hours(1), hours(12), hours(48)]);
    let earlier = now - Duration::from_hours(3);
    assert_eq!(keeper.wait(&lists[0], earlier), Some(Duration::ZERO));
    keeper.want(lists.clone(), Updates::OnlyNew);
    let later = now + Duration::from_hours(1000);
    assert_eq!(keeper.wait(&lists[0], later), None);
    let new = list("never held");
    assert_eq!(keeper.wait(&new, later), Some(Duration::ZERO));
    keeper.want(lists, Updates::Never);
    keeper.asked.insert(new.address.clone());
    assert_eq!(keeper.wait(&new, later), None);
}

fn keeper(folder: &TempDir) -> Keeper {
    Keeper {
        shelf: Shelf::open(folder.path()).unwrap(),
        reader: Reader::new(session_stores()),
        filter: Arc::default(),
        shown: Arc::new(Shown {
            states: Mutex::default(),
            checking: AtomicBool::new(false),
            changed: Box::new(|| {}),
        }),
        wanted: Vec::new(),
        updates: Updates::WhenDue,
        missed: HashMap::new(),
        asked: HashSet::new(),
        started: false,
    }
}
