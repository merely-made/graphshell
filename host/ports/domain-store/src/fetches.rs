use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::RecordMere;

const RETRY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Fetches {
    later: BTreeMap<String, Instant>,
}

impl Fetches {
    pub fn fetch(
        &mut self,
        mere: &impl RecordMere,
        missing: impl IntoIterator<Item = (String, Value)>,
        mut keep: impl FnMut(&str, Vec<u8>) -> Result<(), String>,
    ) -> Result<bool, String> {
        let mut fetched = false;
        for (name, reference) in missing {
            let waits = self.later.get(&name);
            if waits.is_some_and(|until| Instant::now() < *until) {
                continue;
            }
            match mere.body(reference) {
                Ok(bytes) => {
                    keep(&name, bytes)?;
                    self.later.remove(&name);
                    fetched = true;
                },
                Err(reason) => {
                    eprintln!("audio from another device is not here yet: {reason}");
                    self.later.insert(name, Instant::now() + RETRY);
                },
            }
        }
        Ok(fetched)
    }
}
