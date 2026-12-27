mod djinn;

use super::*;
use community_records::Access;
use domain_store::test_support::SyntheticMere;
use std::sync::Arc;

const ROOT: [u8; 32] = [7; 32];
const MOOT: Moot = Moot([1; 32]);
const WRITES: Standing = Standing::Member {
    access: Some(Access::Write),
};

fn opened(joined: bool, standing: Standing, at_ms: u64) -> Note {
    Note {
        event: if joined { Event::Joined } else { Event::Open },
        persona: persona_of(&ROOT),
        moot: MOOT,
        at_ms,
        found: Some(Found {
            founder: Some([9; 32]),
            name: Some("River\nside".into()),
            standing,
            place: Some(Place {
                root: [2; 32],
                chat: [3; 32],
                default_channel: "general".into(),
            }),
        }),
    }
}

fn told(event: Event, at_ms: u64) -> Note {
    Note {
        event,
        found: None,
        ..opened(false, WRITES, at_ms)
    }
}

fn line(one: &Listed) -> String {
    let community = &one.belonging.community;
    let is = match (community.chosen, &one.belonging.seen) {
        (Chosen::Left, _) => format!("left at {}", community.at_ms),
        (_, Some(seen)) if seen.standing == WRITES => "writes".into(),
        (_, seen) => format!("{:?}", seen.as_ref().map(|seen| seen.standing)),
    };
    format!(
        "{}: {is}{}",
        one.name(),
        if one.here { ", here" } else { "" }
    )
}

struct Device {
    folder: tempfile::TempDir,
    keeper: Keeper,
}

fn device(mere: Option<&SyntheticMere>, folder: tempfile::TempDir) -> Device {
    let marker = folder.path().join(HERE);
    let here = move || marker.exists().then_some(MOOT).into_iter().collect();
    let mere = mere.cloned();
    let open = move || {
        let mere = mere.clone().ok_or("Djinn is not running")?;
        Ok((mere, persona_of(&ROOT)))
    };
    let every = Duration::from_millis(20);
    let keeper = Keeper::start(folder.path(), open, here, every, Arc::new(|| {})).unwrap();
    Device { folder, keeper }
}

impl Device {
    fn new(mere: &SyntheticMere) -> Self {
        device(Some(mere), tempfile::tempdir().unwrap())
    }

    fn shows(&self, wanted: &[&str]) {
        let patience = Duration::from_secs(20);
        loop {
            let report = self.keeper.reports.recv_timeout(patience);
            if let Report::Listed(all) = report.unwrap_or_else(|_| panic!("never {wanted:?}"))
                && all.iter().map(line).eq(wanted.iter().copied())
            {
                return;
            }
        }
    }

    fn told(&self, note: Note) {
        self.keeper.notes.command(note);
    }
}

const HERE: &str = "open-here";
const AWAY: &str = "River side: writes";

#[test]
fn a_place_is_listed_on_another_device_and_leaving_it_shows() {
    let mere = SyntheticMere::default();
    let (desk, laptop) = (Device::new(&mere), Device::new(&mere));
    std::fs::write(desk.folder.path().join(HERE), []).unwrap();
    desk.told(opened(true, WRITES, 10));
    desk.shows(&["River side: writes, here"]);
    laptop.shows(&[AWAY]);
    desk.told(opened(false, Standing::GrantRevoked, 20));
    desk.shows(&["River side: Some(GrantRevoked), here"]);
    laptop.told(told(Event::Left, 30));
    laptop.shows(&["River side: left at 30"]);
    desk.shows(&["River side: left at 30, here"]);
    desk.told(opened(false, WRITES, 40));
    desk.told(opened(true, WRITES, 50));
    laptop.shows(&[AWAY]);
}

#[test]
fn one_taken_off_the_list_is_not_put_back_by_being_open() {
    let mere = SyntheticMere::default();
    let (desk, laptop) = (Device::new(&mere), Device::new(&mere));
    desk.told(opened(true, WRITES, 10));
    desk.shows(&[AWAY]);
    laptop.shows(&[AWAY]);
    laptop.told(told(Event::Forgotten, 20));
    laptop.shows(&[]);
    desk.shows(&[]);
    let folder = desk.folder;
    drop(desk.keeper);
    let desk = device(Some(&mere), folder);
    desk.told(opened(false, WRITES, 30));
    desk.shows(&[]);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(mere.head(), Records::default());
    desk.told(opened(true, WRITES, 40));
    laptop.shows(&[AWAY]);
}

#[test]
fn what_happens_while_djinn_is_closed_is_sent_when_it_returns() {
    let closed = device(None, tempfile::tempdir().unwrap());
    closed.told(opened(true, WRITES, 10));
    closed.told(opened(false, Standing::GrantRevoked, 20));
    let mut other = opened(true, WRITES, 10);
    other.persona = persona_of(&[8; 32]);
    other.moot = Moot([5; 32]);
    closed.told(other.clone());
    let path = closed.folder.path().join(FILE);
    let waiting = || -> Vec<Note> {
        let bytes = std::fs::read(&path).unwrap_or_else(|_| b"{}".to_vec());
        serde_json::from_slice::<Held>(&bytes).map_or_else(|_| Vec::new(), |held| held.waiting)
    };
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while waiting().len() < 3 {
        assert!(std::time::Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    }
    let Device { folder, keeper } = closed;
    drop(keeper);
    let mere = SyntheticMere::default();
    let open = device(Some(&mere), folder);
    open.shows(&["River side: Some(GrantRevoked)"]);
    assert_eq!(
        waiting(),
        [other],
        "another persona's waits for that persona"
    );
}

#[test]
fn two_applications_that_open_the_same_community_list_it_once() {
    let mere = SyntheticMere::default();
    let (one, other) = (Device::new(&mere), Device::new(&mere));
    let mut campaign = opened(false, WRITES, 10);
    let found = campaign.found.as_mut().unwrap();
    (found.founder, found.name, found.place) = (None, None, None);
    found.standing = Standing::Member { access: None };
    one.told(campaign.clone());
    one.shows(&["Place 01010101: Some(Member { access: None })"]);
    other.told(opened(true, WRITES, 20));
    one.shows(&[AWAY]);
    campaign.at_ms = 25;
    one.told(campaign.clone());
    campaign.at_ms = 30;
    campaign.found.as_mut().unwrap().standing = Standing::GrantRevoked;
    one.told(campaign);
    other.shows(&["River side: Some(GrantRevoked)"]);
    let [held] = listed(&mere.head()).unwrap().try_into().unwrap();
    assert_eq!(held.community.founder, Some([9; 32]));
    assert!(held.place.is_some());
}
