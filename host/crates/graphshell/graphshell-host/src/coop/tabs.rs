//! Admission for independently invited browser identities. The verified
//! browser subject is distinct from native carrier and owner identities.
//! Rights and endpoint leases lapse; durable deposits retain attribution.
use super::*;
use parts::{Member, Person};

impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> Owner<B> {
    pub(super) fn admit_tab(&mut self, lease: Uuid, member: Member) -> Result<(), String> {
        if self.access_guard.as_ref().is_some_and(|guard| !guard())
            || self.owner_root() == member.person
            || member.expires <= now_ms()
            || self.saved.members.iter().any(|g| {
                g.invitation.guest.root() == member.person
                    || g.invitation.guest.peer() == member.person
            })
        {
            return Err("Use a separate invited browser identity".into());
        }
        if let Some((prior, grant)) = self.active.tabs.get(&member.person) {
            if *prior != lease || grant.expires <= now_ms() {
                return Err("Browser invitation retired".into());
            }
            return Ok(());
        }
        if member.permissions != Default::default() {
            return Err("Grant permissions after admission".into());
        }
        self.active.tabs.insert(member.person, (lease, member));
        Ok(())
    }
    pub(super) fn tab_data(&self, lease: Uuid, person: Person) -> Result<Data, String> {
        if self.access_guard.as_ref().is_some_and(|guard| !guard()) {
            return Err("Owner unavailable".into());
        }
        let (_, member) = self
            .active
            .tabs
            .get(&person)
            .filter(|(id, m)| *id == lease && m.expires > now_ms())
            .ok_or("Browser invitation ended")?;
        let mut data = self.owner_data();
        // An independently invited browser is not the owner reviewing
        // item proposals. Its negotiated presence is the parts view.
        data.live = Default::default();
        data.guest = Some(hex(&person));
        data.access = if member.editor { "editor" } else { "reader" }.into();
        data.parts = Some(self.part_view_for(person, member.permissions));
        data.record_actions.clear();
        Ok(data)
    }
    pub fn end_browser(&mut self, person: Person) -> bool {
        if let Some((_, m)) = self.active.tabs.get_mut(&person) {
            m.expires = 0;
            self.active.disconnect(person, None);
            true
        } else {
            false
        }
    }
    pub fn end_browsers(&mut self) {
        let tabs = std::mem::take(&mut self.active.tabs);
        for person in tabs.keys() {
            self.active.disconnect(*person, None)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::coop::tests::fixture;
    use chirograph::document::{Edition, Part, Reading};
    use parts::{Action, Mode, Permissions, Selection, Terms};
    #[test]
    fn a_retired_tab_cannot_change_its_frozen_audience_or_serve_live_content() {
        let (mut owner, a, _, _) = pollster::block_on(fixture(muniment::MemoryBackend::new()));
        let id = Uuid::new_v4();
        let person = [225; 32];
        let member = Member {
            person,
            expires: now_ms() + 120000,
            editor: true,
            permissions: Default::default(),
        };
        owner.admit_tab(id, member.clone()).unwrap();
        assert!(owner.admit_tab(Uuid::new_v4(), member.clone()).is_err());
        assert!(
            !owner
                .tab_data(id, person)
                .unwrap()
                .parts()
                .unwrap()
                .permissions
                .contribute
        );
        pollster::block_on(owner.set_permissions(&a, person, Permissions::OWNER)).unwrap();
        let mut reading = Reading::new(Edition::new("source", "selection", "1", "text"));
        let mut part = Part::new("p", "text/plain", "Passage");
        part.text = Some("Disclosed text".into());
        reading.push(None, part);
        let clip = Selection {
            reading,
            assets: Default::default(),
            credit: "Approved source".into(),
        };
        let sid = ProjectionSession("tab".into());
        for mode in [Mode::Deposit, Mode::Live] {
            let data = owner.tab_data(id, person).unwrap();
            let terms = Terms {
                mode,
                point: true,
                retain: false,
                export: false,
            };
            let c = data
                .preview(
                    clip.clone(),
                    terms,
                    [owner.owner_root(), person].into(),
                    None,
                )
                .unwrap()
                .confirm(&data)
                .unwrap();
            pollster::block_on(owner.apply_parts(data.parts.unwrap(), sid.clone(), c)).unwrap();
        }
        let before = owner.tab_data(id, person).unwrap();
        let cmd = before.part_command(Action::EndSession).unwrap();
        pollster::block_on(owner.apply_parts(before.parts.unwrap(), sid, cmd)).unwrap();
        let items = owner.owner_data().parts.unwrap().items;
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| item.contributor == person
            && item.available == (item.terms.mode == Mode::Deposit)));
        owner.end_browser(person);
        assert!(owner.tab_data(id, person).is_err());
        assert!(owner.admit_tab(id, member).is_err());
        assert_eq!(owner.owner_data().parts.unwrap().items, items);
    }
}
