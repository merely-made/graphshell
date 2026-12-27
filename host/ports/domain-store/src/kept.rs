use std::sync::{Arc, Mutex, MutexGuard};

use mere_records::keyed::{Merging, Records};

use crate::versions::{self, Arranged, Replaced};
use crate::{OtherDevices, RecordMere, Side, Step, err};

pub type Reload<'a> = &'a mut dyn FnMut() -> Result<(), String>;

struct State {
    shown: Records,
    kept: Records,
    mark: Option<Vec<u8>>,
    apart: Option<String>,
    replaced: Option<Replaced>,
}

pub struct Kept<M, R> {
    mere: M,
    rules: R,
    state: Mutex<State>,
}

impl<M: RecordMere, R: Merging + Clone + Send + Sync + 'static> Kept<M, R> {
    pub fn open(mere: M, rules: R, mark: Option<&[u8]>) -> Result<Self, String> {
        let own = |head: &Records| mark == Some(mark_of(head).as_slice());
        let now = versions::arrange(&rules, &mere.lines()?, own);
        Ok(Self {
            mere,
            rules,
            state: Mutex::new(State {
                shown: now.records.clone(),
                kept: now.records,
                mark: None,
                apart: now.apart,
                replaced: None,
            }),
        })
    }

    pub fn mere(&self) -> &M {
        &self.mere
    }

    pub fn shown(&self) -> Records {
        self.state().shown.clone()
    }

    pub fn mark(&self) -> Vec<u8> {
        let state = &mut *self.state();
        let kept = &state.kept;
        state.mark.get_or_insert_with(|| mark_of(kept)).clone()
    }

    pub fn save<T>(
        &self,
        change: impl FnOnce(&mut Records) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut state = self.state();
        let mut records = state.shown.clone();
        let value = change(&mut records)?;
        if records == state.shown {
            return Ok(value);
        }
        let (base, ours, kept) = (state.shown.clone(), records.clone(), state.kept.clone());
        let seen: Arc<Mutex<Option<Arranged>>> = Arc::default();
        let (noted, rules) = (seen.clone(), self.rules.clone());
        let written = self.mere.update(Box::new(move |lines| {
            let now = versions::arrange(&rules, lines, |head| *head == kept);
            let step = now.saving(&rules, &base, &ours);
            *noted.lock().map_err(err)? = Some(now);
            Ok(step)
        }))?;
        if let Some(now) = seen.lock().map_err(err)?.take() {
            let replaced = now.replaced_by(&self.rules, &state.shown, &records);
            if replaced.is_some() {
                state.replaced = replaced;
            }
            state.apart = now.apart;
        }
        state.shown = records;
        (state.kept, state.mark) = (written, None);
        Ok(value)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn settle(&self, side: Side) -> Result<(), String> {
        let mut state = self.state();
        let (kept, rules) = (state.kept.clone(), self.rules.clone());
        let written = match (&state.apart, &state.replaced, side) {
            (Some(_), ..) => self.mere.update(Box::new(move |lines| {
                let chosen = versions::favour(&rules, lines, &kept, side);
                Ok(Step::Together(chosen))
            }))?,
            (None, Some(replaced), Side::Other) => {
                let replaced = replaced.clone();
                self.mere.update(Box::new(move |lines| {
                    let now = versions::arrange(&rules, lines, |head| *head == kept);
                    match now.apart {
                        Some(reason) => Err(reason),
                        None => Ok(Step::Together(replaced.restored(&rules, &now.records))),
                    }
                }))?
            },
            _ => {
                state.replaced = None;
                return Ok(());
            },
        };
        state.shown = written.clone();
        (state.kept, state.mark) = (written, None);
        (state.apart, state.replaced) = (None, None);
        Ok(())
    }

    fn show(&self, before: Records, reload: Reload<'_>) -> Result<(), String> {
        if self.state().shown == before {
            return Ok(());
        }
        reload().inspect_err(|_| self.state().shown = before)
    }
}

impl<M: RecordMere, R: Merging + Clone + Send + Sync + 'static> OtherDevices for Kept<M, R> {
    fn difference(&self) -> Option<String> {
        let state = self.state();
        let replaced = state.replaced.as_ref().map(|replaced| &replaced.reason);
        state.apart.as_ref().or(replaced).cloned()
    }

    fn waiting(&self) -> Result<bool, String> {
        let differs = {
            let state = self.state();
            state.kept != state.shown
        };
        if differs || !self.mere.moved()? {
            return Ok(differs);
        }
        loop {
            let kept = self.state().kept.clone();
            let lines = self.mere.lines()?;
            let next = versions::arrange(&self.rules, &lines, |head| *head == kept);
            let state = self.state();
            if state.kept == kept {
                return Ok(next.records != state.shown || next.apart != state.apart);
            }
        }
    }

    fn admit(&self, reload: Reload<'_>) -> Result<(), String> {
        let (shown, kept, apart) = {
            let mut state = self.state();
            let lines = self.mere.lines()?;
            let next = versions::arrange(&self.rules, &lines, |head| *head == state.kept);
            let shown = std::mem::replace(&mut state.shown, next.records.clone());
            let kept = std::mem::replace(&mut state.kept, next.records);
            state.mark = None;
            (shown, kept, std::mem::replace(&mut state.apart, next.apart))
        };
        self.show(shown, reload).inspect_err(|_| {
            let mut state = self.state();
            (state.kept, state.mark, state.apart) = (kept, None, apart);
        })
    }

    fn choose(&self, side: Side, reload: Reload<'_>) -> Result<(), String> {
        let before = self.shown();
        self.settle(side)?;
        self.show(before, reload)
    }
}

fn mark_of(records: &Records) -> Vec<u8> {
    let hash = blake3::hash(records.canonical().as_bytes());
    hash.to_hex().as_bytes().to_vec()
}
