use super::{State, View};
use cambium::{FileEvent, FileFilter, button, el, open_file};
use mere_overmap::owner_window::{FriendReadingControl, FriendReadingStatus, Request};

#[derive(Default)]
pub(super) struct Friends {
    pub status: FriendReadingStatus,
    shown: bool,
    choosing: bool,
}

impl State {
    pub(super) fn friend_actions(&self) -> Vec<View> {
        use FriendReadingControl::{Enable, Permit, Withdraw};
        let Friends {
            status,
            shown,
            choosing,
        } = &self.friends;
        if !status.available {
            return vec![];
        }
        let mut rows: Vec<View> = vec![Box::new(
            button("Reading for friends", |s: &mut State, _| {
                s.friends.shown = !s.friends.shown;
            })
            .attr("aria-expanded", shown.to_string()),
        )];
        if !shown {
            return rows;
        }
        let on = status.enabled;
        rows.push(Box::new(el(
            "p",
            "A friend without Djinn can read Gemini pages through this computer. This computer fetches the pages, so it learns which ones they read, and the sites see its address.",
        )));
        rows.push(Box::new(button(
            if on {
                "Stop reading for friends"
            } else {
                "Read Gemini pages for friends"
            },
            move |s: &mut State, _| s.request(Request::FriendReading(Enable(!on))),
        )));
        if on {
            rows.push(Box::new(open_file(
                button("Answer a friend's request…", |s: &mut State, _| {
                    s.friends.choosing = true;
                }),
                *choosing,
                FileFilter::extensions(["json"]),
                |s: &mut State, files: FileEvent| {
                    s.friends.choosing = false;
                    if let Some(file) = files.files.into_iter().next() {
                        s.request(Request::FriendReading(Permit(file.bytes)));
                    }
                },
            )));
        }
        for (id, friend) in &status.issued {
            let id = id.clone();
            rows.push(Box::new(button(
                format!("Withdraw permission: {friend}"),
                move |s: &mut State, _| s.request(Request::FriendReading(Withdraw(id.clone()))),
            )));
        }
        rows
    }
}
