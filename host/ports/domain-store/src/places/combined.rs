//! Combined views are read-only. Never compute a write stamp from a union.
use super::*;

impl Panel {
    pub(super) fn combine(&mut self, index: usize) {
        let (Some(config), Some(s)) = (&mut self.config, &self.state) else {
            return;
        };
        let Some(here) = s.browsing else { return };
        let Some((home, _)) = s.choices.homes.get(index) else {
            return;
        };
        let extra = Location {
            persona: here.persona,
            home: *home,
        };
        if here == extra {
            return;
        }
        if config.together.contains(&extra) {
            config.together.retain(|l| *l != extra)
        } else {
            config.together.push(extra)
        }
        self.linking = None;
        self.model.expanded = true;
        self.skip = 0;
        self.request(Some(here), Request::Read);
    }
}

/// Always fetch all included homes again. Never continue to display a
/// cached extra after access or the resident persona changes.
pub(super) async fn collect(
    client: &mut Client,
    base: &mut Reading,
    choices: &Choices,
    extra: &[Location],
) -> Result<(), String> {
    if extra.is_empty() {
        return Ok(());
    }
    let name = |id| {
        choices
            .homes
            .iter()
            .enumerate()
            .find_map(|(index, (home, label))| {
                (*home == id).then(|| format!("{} · {}", index + 1, label))
            })
            .ok_or("The Mere is no longer available")
    };
    let prefix = name(base.home)?;
    scope(base, &prefix);
    for address in extra {
        choices.confirm(*address)?;
        if address.home == base.home {
            continue;
        }
        let mut more = client.read(address.home).await?.reading;
        if more.home != address.home {
            return Err("The resident returned a different Mere".into());
        }
        scope(&mut more, &name(address.home)?);
        extend(base, more);
    }
    Ok(())
}
fn scope(reading: &mut Reading, name: &str) {
    for owner in &mut reading.owners {
        owner.domain = format!("{name} · {}", owner.domain)
    }
    for fact in &mut reading.facts {
        fact.domain = format!("{name} · {}", fact.domain)
    }
}

fn extend(base: &mut Reading, more: Reading) {
    base.incomplete |= more.incomplete;
    base.owners.extend(more.owners);
    let mut seen: std::collections::BTreeSet<_> = base.facts.iter().map(|f| f.reference).collect();
    base.facts
        .extend(more.facts.into_iter().filter(|f| seen.insert(f.reference)));
    base.edges.extend(more.edges);
}
