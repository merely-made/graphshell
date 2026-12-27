use std::sync::{Arc, Mutex, MutexGuard};

use mere_records::keyed::Records;
use mere_resident::domain_client::Versions;
use serde_json::Value;

use crate::{Change, RecordDomain, RecordMere, Select, Step};

type Line = (Vec<Records>, Vec<Records>);

#[derive(Clone, Default)]
pub struct SyntheticMere {
    lines: Arc<Mutex<Vec<Line>>>,
    bodies: Arc<Mutex<Vec<Vec<u8>>>>,
    select: Option<Select>,
}

impl SyntheticMere {
    pub fn versions(&self) -> Vec<Versions<Records>> {
        let lines = held(&self.lines).clone().into_iter();
        lines
            .filter(|line| self.wants(line))
            .map(|(heads, shared)| Versions {
                heads,
                shared,
                retired: false,
            })
            .collect()
    }

    fn wants(&self, (heads, _): &Line) -> bool {
        let select = self.select.as_ref();
        select.is_none_or(|select| heads.iter().any(|head| select(head)))
    }

    pub fn head(&self) -> Records {
        let lines = held(&self.lines);
        let first = lines.iter().find(|line| self.wants(line));
        let head = first.and_then(|(heads, _)| heads.first());
        head.cloned().unwrap_or_default()
    }

    pub fn part(&self) -> (Self, Self) {
        let head = self.head();
        let side = || Self {
            lines: Arc::new(Mutex::new(vec![(vec![head.clone()], Vec::new())])),
            bodies: self.bodies.clone(),
            select: self.select.clone(),
        };
        (side(), side())
    }

    pub fn reverse(&self) {
        for (heads, _) in held(&self.lines).iter_mut() {
            heads.reverse();
        }
    }

    pub fn meet(&self, other: &Self, shared: Vec<Records>) {
        let met = vec![(vec![self.head(), other.head()], shared)];
        held(&self.lines).clone_from(&met);
        *held(&other.lines) = met;
    }
}

impl RecordMere for SyntheticMere {
    fn lines(&self) -> Result<Vec<Versions<Records>>, String> {
        Ok(self.versions())
    }

    fn moved(&self) -> Result<bool, String> {
        Ok(true)
    }

    fn store(&self, body: Vec<u8>) -> Result<Value, String> {
        let mut bodies = held(&self.bodies);
        bodies.push(body);
        Ok((bodies.len() - 1).into())
    }

    fn body(&self, reference: Value) -> Result<Vec<u8>, String> {
        let at = reference.as_u64().and_then(|at| usize::try_from(at).ok());
        let bodies = held(&self.bodies);
        let body = at.and_then(|at| bodies.get(at));
        body.cloned().ok_or_else(|| "unreachable".into())
    }

    fn update(&self, change: Change) -> Result<Records, String> {
        let step = change(&self.versions())?;
        let mut lines = held(&self.lines);
        Ok(match step {
            Step::Together(records) => {
                lines.retain(|line| !self.wants(line));
                lines.push((vec![records.clone()], Vec::new()));
                records
            },
            Step::Apart {
                line,
                head,
                records,
            } => {
                let mut wanted = lines.iter_mut().filter(|line| self.wants(line));
                let (heads, _) = wanted.nth(line).ok_or("that version is gone")?;
                heads[head] = records.clone();
                records
            },
        })
    }
}

impl RecordDomain for SyntheticMere {
    fn only(&self, _: &str, select: Select) -> Self {
        Self {
            select: Some(select),
            ..self.clone()
        }
    }

    fn discard(&self) -> Result<(), String> {
        held(&self.lines).retain(|line| !self.wants(line));
        Ok(())
    }
}

fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|error| error.into_inner())
}
