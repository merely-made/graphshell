//! Asking a guest about what a save changes.

use std::collections::BTreeSet;
use std::time::Instant;

use guest_sandbox::{Floor, Guest, GuestStore, wasmtime};
use wasmtime::component::{Component, InstancePre};

use crate::{AuthorityComponent, Metrics, Verdict};

mod bindings {
    use guest_sandbox::wasmtime;

    wasmtime::component::bindgen!({
        path: "../wit",
        world: "domain-change-check",
        exports: { default: async },
    });
}

pub use bindings::exports::mere::script::domain_changes::{
    Answer, Changed, Facet, Found, Shown, Statement, Wanted,
};

const EXPORT: &str = "mere:script/domain-changes@0.1.0";

/// The changes given in one call come to no more than this, unless a single
/// one does.
pub const CALL_BYTES: usize = 4 * 1024 * 1024;

/// How often one call may be answered with what else it has to see.
pub const MOST_ROUNDS: usize = 4;

pub(crate) struct Check(bindings::DomainChangeCheckPre<Guest<()>>);

impl Check {
    pub(crate) fn of(component: &Component, linked: &InstancePre<Guest<()>>) -> wasmtime::Result<Option<Self>> {
        match component.get_export_index(None, EXPORT) {
            Some(_) => bindings::DomainChangeCheckPre::new(linked.clone()).map(|pre| Some(Self(pre))),
            None => Ok(None),
        }
    }
}

fn size_of(shown: &Shown) -> usize {
    let facets = shown.facets.iter().map(|facet| facet.name.len() + facet.value_json.len());
    let statements = shown.statements.iter();
    let statements = statements.map(|one| one.id.len() + one.predicate.len() + one.to.len());
    shown.iri.len() + facets.chain(statements).sum::<usize>()
}

fn size_of_change(changed: &Changed) -> usize {
    let sides = [&changed.was, &changed.is].into_iter().flatten();
    changed.iri.len() + sides.map(size_of).sum::<usize>()
}

/// Where each call's changes end.
fn cut(changed: &[Changed]) -> Vec<&[Changed]> {
    let (mut calls, mut from, mut bytes) = (Vec::new(), 0, 0);
    for (at, one) in changed.iter().enumerate() {
        let size = size_of_change(one);
        if at > from && bytes + size > CALL_BYTES {
            calls.push(&changed[from..at]);
            (from, bytes) = (at, 0);
        }
        bytes += size;
    }
    if from < changed.len() {
        calls.push(&changed[from..]);
    }
    calls
}

fn key(wanted: &Wanted) -> (bool, &str) {
    match wanted {
        Wanted::One(iri) => (false, iri),
        Wanted::Under(iri) => (true, iri),
    }
}

impl AuthorityComponent {
    /// Whether the guest can judge a save by its changes.
    pub fn checks_changes(&self) -> bool {
        self.changes.is_some()
    }

    /// Judges a save by its changes. `find` answers from the graph as it is
    /// after the save. `None` when the guest has no such check.
    pub fn check_changes(
        &self,
        changed: &[Changed],
        mut find: impl FnMut(&[Wanted]) -> Result<Vec<Shown>, String>,
    ) -> Option<(Verdict, Metrics)> {
        let check = self.changes.as_ref()?;
        let mut spent = Metrics::default();
        for call in cut(changed) {
            let (verdict, metrics) = self.check_call(check, call, &mut find);
            spent.fuel += metrics.fuel;
            spent.elapsed += metrics.elapsed;
            spent.peak_memory = spent.peak_memory.max(metrics.peak_memory);
            if verdict != Verdict::Admitted {
                return Some((verdict, spent));
            }
        }
        Some((Verdict::Admitted, spent))
    }

    fn check_call(
        &self,
        check: &Check,
        changed: &[Changed],
        find: &mut impl FnMut(&[Wanted]) -> Result<Vec<Shown>, String>,
    ) -> (Verdict, Metrics) {
        let mut spent = Metrics::default();
        let mut found = Found { asked: Vec::new(), shown: Vec::new() };
        let given: usize = changed.iter().map(size_of_change).sum();
        for _ in 0..MOST_ROUNDS {
            let bytes = given + found.shown.iter().map(size_of).sum::<usize>();
            if bytes > self.budget().candidate_bytes {
                let asked: Vec<&str> = found.asked.iter().map(|wanted| key(wanted).1).collect();
                let reason = format!(
                    "the check reads {bytes} bytes, over the {} byte budget, for {}",
                    self.budget().candidate_bytes,
                    asked.join(", ")
                );
                return (Verdict::Trapped(reason), spent);
            }
            let (answer, metrics) = match self.ask(check, changed, &found) {
                Ok(asked) => asked,
                Err(trap) => return (Verdict::Trapped(format!("{trap:#}")), spent),
            };
            spent.fuel += metrics.fuel;
            spent.elapsed += metrics.elapsed;
            spent.peak_memory = spent.peak_memory.max(metrics.peak_memory);
            let more = match answer {
                Ok(Answer::Accepted) => return (Verdict::Admitted, spent),
                Ok(Answer::More(more)) => more,
                Err(reason) => return (Verdict::Refused(reason), spent),
            };
            let known: BTreeSet<_> = found.asked.iter().map(key).collect();
            if more.iter().all(|wanted| known.contains(&key(wanted))) {
                return (Verdict::Trapped("the check asks for what it was given".into()), spent);
            }
            found.asked.extend(more);
            found.shown = match find(&found.asked) {
                Ok(shown) => shown,
                Err(reason) => return (Verdict::Refused(reason), spent),
            };
        }
        let reason = format!("the check asked for more {MOST_ROUNDS} times");
        (Verdict::Trapped(reason), spent)
    }

    fn ask(
        &self,
        check: &Check,
        changed: &[Changed],
        found: &Found,
    ) -> wasmtime::Result<(Result<Answer, String>, Metrics)> {
        let budget = self.budget().sandbox();
        let mut store = GuestStore::new(&self.engine, Floor::Pure, budget, Vec::new(), ())?;
        let started = Instant::now();
        let guest = store.run(|store| check.0.instantiate_async(store))?;
        let changes = guest.mere_script_domain_changes();
        let answer = store.run_on(|store| changes.call_check(store, changed, found))?;
        let metrics = Metrics {
            fuel: store.fuel_used(),
            peak_memory: store.peak_memory(),
            elapsed: started.elapsed(),
        };
        Ok((answer, metrics))
    }
}
