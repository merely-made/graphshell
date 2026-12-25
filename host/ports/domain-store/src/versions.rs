use mere_records::keyed::{Conflict, Merging, Records};
use mere_resident::domain_client::{Versions, combine};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    This,
    Other,
}

pub enum Step {
    Together(Records),
    Apart {
        line: usize,
        head: usize,
        records: Records,
    },
}

pub struct Arranged {
    pub records: Records,
    pub apart: Option<String>,
    at: (usize, usize),
}

#[derive(Clone)]
pub struct Replaced {
    pub reason: String,
    base: Records,
    theirs: Records,
}

impl Replaced {
    pub fn restored(&self, rules: &impl Merging, now: &Records) -> Records {
        rules.prefer(std::slice::from_ref(&self.base), &self.theirs, now)
    }
}

impl Arranged {
    /// `prefer` and `merge` would only give `ours` back when nothing arrived.
    pub fn saving(&self, rules: &impl Merging, base: &Records, ours: &Records) -> Step {
        if self.apart.is_none() && self.records == *base {
            let mut records = ours.clone();
            rules.complete(&mut records);
            return Step::Together(records);
        }
        let records = rules.prefer(std::slice::from_ref(base), ours, &self.records);
        match self.apart {
            None => Step::Together(records),
            Some(_) => Step::Apart {
                line: self.at.0,
                head: self.at.1,
                records,
            },
        }
    }

    pub fn replaced_by(
        &self,
        rules: &impl Merging,
        base: &Records,
        ours: &Records,
    ) -> Option<Replaced> {
        if self.records == *base {
            return None;
        }
        let shared = std::slice::from_ref(base);
        let conflict = rules.merge(shared, ours, &self.records).err()?;
        Some(Replaced {
            reason: told(conflict),
            base: base.clone(),
            theirs: self.records.clone(),
        })
    }
}

pub fn arrange(
    rules: &impl Merging,
    lines: &[Versions<Records>],
    own: impl Fn(&Records) -> bool,
) -> Arranged {
    let at = standing(lines, own);
    match combine(lines, |shared, ours, theirs| {
        rules.merge(shared, ours, theirs)
    }) {
        Ok(records) => Arranged {
            records: records.unwrap_or_default(),
            apart: None,
            at,
        },
        Err(conflict) => Arranged {
            records: lines[at.0].heads[at.1].clone(),
            apart: Some(told(conflict)),
            at,
        },
    }
}

pub fn favour(
    rules: &impl Merging,
    lines: &[Versions<Records>],
    kept: &Records,
    side: Side,
) -> Records {
    let own = standing(lines, |head| head == kept);
    let start = match side {
        Side::This => own,
        Side::Other => places(lines).find(|at| *at != own).unwrap_or(own),
    };
    let Some(first) = lines.get(start.0) else {
        return kept.clone();
    };
    let fold = |line: &Versions<Records>, from: usize| {
        let rest = line.heads.iter().enumerate().filter(|(n, _)| *n != from);
        rest.fold(line.heads[from].clone(), |chosen, (_, head)| {
            rules.prefer(&line.shared, &chosen, head)
        })
    };
    let mut chosen = fold(first, start.1);
    for (n, line) in lines.iter().enumerate() {
        if n != start.0 && !line.heads.is_empty() {
            let known: &[Records] = if line.retired { &line.shared } else { &[] };
            chosen = rules.prefer(known, &chosen, &fold(line, 0));
        }
    }
    chosen
}

fn places(lines: &[Versions<Records>]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let lines = lines.iter().enumerate();
    lines.flat_map(|(line, held)| (0..held.heads.len()).map(move |head| (line, head)))
}

fn standing(lines: &[Versions<Records>], own: impl Fn(&Records) -> bool) -> (usize, usize) {
    let held = places(lines).find(|(line, head)| own(&lines[*line].heads[*head]));
    held.or_else(|| places(lines).next()).unwrap_or_default()
}

fn told(conflict: Conflict) -> String {
    match conflict {
        Conflict::Records(keys) => format!(
            "another device changed the same thing ({})",
            keys.into_iter().collect::<Vec<_>>().join(", ")
        ),
        Conflict::Together(reason) => {
            format!("changes from another device do not fit with these: {reason}")
        },
    }
}
