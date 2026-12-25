use std::collections::VecDeque;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::host::Level;
use crate::store::write_whole;

pub const DEFAULT_RUNS_KEPT: usize = 1000;

/// One run, and the exact code that did it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    pub at_unix: u64,
    /// The pack's id, or the name of whatever else ran.
    pub name: String,
    /// Its checksum, `sha256:<hex>`. `PackHost::kept_pack` opens a pack's.
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    pub command: String,
    /// What it ran on, in the app's own terms: a document, a graph.
    pub target: Option<String>,
    /// Ids of the things it changed.
    pub changed: Vec<String>,
    /// The app's own receipt for the change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<serde_json::Value>,
}

/// The run log, newest first in memory and appended as JSON lines on disk.
pub struct RunLog {
    path: PathBuf,
    kept: usize,
    records: VecDeque<RunRecord>,
    lines: usize,
}

impl RunLog {
    pub fn open(path: PathBuf, kept: usize) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut records: VecDeque<RunRecord> = text
            .lines()
            .rev()
            .filter_map(|line| match serde_json::from_str(line) {
                Ok(record) => Some(record),
                Err(error) => {
                    tracing::warn!(%error, "skipped an unreadable command pack run");
                    None
                },
            })
            .collect();
        let kept = kept.max(1);
        records.truncate(kept);
        Self {
            path,
            kept,
            records,
            lines: text.lines().count(),
        }
    }

    /// Newest first.
    pub fn records(&self) -> impl Iterator<Item = &RunRecord> {
        self.records.iter()
    }

    pub fn that_changed(&self, id: &str) -> Vec<RunRecord> {
        let named = self.records.iter().filter(|run| run.changed.iter().any(|one| one == id));
        named.cloned().collect()
    }

    /// Change saved runs in place. `edit` says whether it changed one.
    pub fn edit(&mut self, mut edit: impl FnMut(&mut RunRecord) -> bool) -> io::Result<()> {
        let mut changed = false;
        for record in &mut self.records {
            changed |= edit(record);
        }
        if changed { self.rewrite() } else { Ok(()) }
    }

    /// Append a run. True when older runs were dropped from the file.
    pub fn push(&mut self, record: RunRecord) -> io::Result<bool> {
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        self.records.push_front(record);
        self.records.truncate(self.kept);
        if self.lines < self.kept.saturating_mul(2) {
            if let Some(parent) = self.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?;
            file.write_all(&line)?;
            self.lines += 1;
            return Ok(false);
        }
        self.rewrite()?;
        Ok(true)
    }

    fn rewrite(&mut self) -> io::Result<()> {
        let mut text = Vec::new();
        for record in self.records.iter().rev() {
            serde_json::to_writer(&mut text, record)?;
            text.push(b'\n');
        }
        write_whole(&self.path, &text)?;
        self.lines = self.records.len();
        Ok(())
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
