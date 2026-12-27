use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::sys;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadSample {
    pub at_ms: u64,
    pub rustc: u32,
    pub cargo: u32,
    pub cpu_queue: Option<f64>,
    pub cpu_busy: Option<f64>,
}

impl LoadSample {
    pub fn take() -> Self {
        let processes = sys::processes();
        let mut ancestors = BTreeSet::new();
        let mut current = std::process::id();
        while ancestors.insert(current) {
            match processes.iter().find(|p| p.pid == current) {
                Some(process) if process.parent != 0 => current = process.parent,
                _ => break,
            }
        }
        let count = |stem: &str| {
            processes
                .iter()
                .filter(|p| !ancestors.contains(&p.pid))
                .filter(|p| {
                    let name = p.name.to_ascii_lowercase();
                    name == stem || name == format!("{stem}.exe")
                })
                .count() as u32
        };
        Self {
            at_ms: crate::now_ms(),
            rustc: count("rustc"),
            cargo: count("cargo"),
            cpu_queue: sys::cpu_queue(),
            cpu_busy: sys::cpu_busy(Duration::from_millis(250)),
        }
    }

    pub fn quiet(&self) -> bool {
        self.rustc == 0 && self.cargo == 0
    }
}

pub fn wait_for_quiet(patience: Duration) -> (LoadSample, Duration, bool) {
    let started = Instant::now();
    loop {
        let sample = LoadSample::take();
        if sample.quiet() || started.elapsed() >= patience {
            let quiet = sample.quiet();
            return (sample, started.elapsed(), quiet);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}
