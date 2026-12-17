// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What one guest instance may spend.

use std::time::Duration;

use wasmtime::ResourceLimiter;

use crate::WATCHDOG_TICK;

/// One instance's limits. Every field is the host's to set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Linear memory, all of the instance's memories together.
    pub mem_bytes: usize,
    /// Watchdog ticks ([`WATCHDOG_TICK`]) one call may run or wait.
    pub epoch_deadline_ticks: u64,
    /// Fuel one call may burn. The same on every machine, unlike the deadline.
    pub fuel: u64,
    /// Host memory the values of one call may take as they leave the guest: a list's length
    /// is the guest's word, read before the list is. Past it the call traps, so it stands
    /// above the largest value any host takes, which a host can then refuse by name.
    pub transfer_bytes: usize,
    /// Elements, all of the instance's tables together.
    pub table_elements: usize,
    pub instances: usize,
    pub tables: usize,
    pub memories: usize,
    /// `log` lines kept, and characters of each.
    pub log_lines: usize,
    pub log_chars: usize,
}

impl Budget {
    /// For a pure world: fuel is the limit and the deadline, ten seconds, only backs it up,
    /// so a slow machine gives the same answer. The fuel is kept low enough to run out first
    /// on Pulley too, which is 8 to 32 times slower (guest runtime plan, Findings 17 to 20).
    #[must_use]
    pub const fn pure() -> Self {
        Self {
            mem_bytes: 64 * 1024 * 1024,
            epoch_deadline_ticks: 2_000,
            fuel: 5_000_000_000,
            transfer_bytes: 32 * 1024 * 1024,
            table_elements: 1 << 20,
            instances: 64,
            tables: 64,
            memories: 16,
            log_lines: 256,
            log_chars: 1024,
        }
    }

    /// For a world with effects: the deadline, one second, is the limit and the fuel backs
    /// it up.
    #[must_use]
    pub const fn interactive() -> Self {
        Self {
            epoch_deadline_ticks: 200,
            fuel: 200_000_000_000,
            ..Self::pure()
        }
    }

    /// The deadline as time.
    #[must_use]
    pub fn deadline(&self) -> Duration {
        let ticks = u32::try_from(self.epoch_deadline_ticks).unwrap_or(u32::MAX);
        WATCHDOG_TICK.saturating_mul(ticks)
    }
}

/// The stricter one: [`Budget::pure`].
impl Default for Budget {
    fn default() -> Self {
        Self::pure()
    }
}

/// Counts an instance's memory and table growth against its budget. Wasmtime's own
/// `StoreLimits` caps each memory alone, so a guest with several could hold several caps.
pub(crate) struct Limiter {
    budget: Budget,
    memory: usize,
    elements: usize,
    pub(crate) peak_memory: usize,
    /// The growth just allowed, undone if the engine then fails to make it.
    last_memory: usize,
    last_elements: usize,
}

impl Limiter {
    pub(crate) fn new(budget: Budget) -> Self {
        Self {
            budget,
            memory: 0,
            elements: 0,
            peak_memory: 0,
            last_memory: 0,
            last_elements: 0,
        }
    }
}

impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let growth = desired.saturating_sub(current);
        let total = self.memory.saturating_add(growth);
        self.peak_memory = self.peak_memory.max(total);
        self.last_memory = 0;
        if total > self.budget.mem_bytes || maximum.is_some_and(|max| desired > max) {
            return Ok(false);
        }
        self.memory = total;
        self.last_memory = growth;
        Ok(true)
    }

    fn memory_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.memory -= std::mem::take(&mut self.last_memory);
        Ok(())
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let growth = desired.saturating_sub(current);
        let total = self.elements.saturating_add(growth);
        self.last_elements = 0;
        if total > self.budget.table_elements || maximum.is_some_and(|max| desired > max) {
            return Ok(false);
        }
        self.elements = total;
        self.last_elements = growth;
        Ok(true)
    }

    fn table_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.elements -= std::mem::take(&mut self.last_elements);
        Ok(())
    }

    fn instances(&self) -> usize {
        self.budget.instances
    }

    fn tables(&self) -> usize {
        self.budget.tables
    }

    fn memories(&self) -> usize {
        self.budget.memories
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_counted_across_memories_and_a_failed_growth_is_undone() {
        let mut limiter = Limiter::new(Budget { mem_bytes: 100, ..Budget::pure() });
        assert!(limiter.memory_growing(0, 60, None).unwrap());
        assert!(!limiter.memory_growing(0, 60, None).unwrap(), "a second memory shares the cap");
        assert_eq!(limiter.peak_memory, 120, "the peak is what was asked for");
        assert!(limiter.memory_growing(60, 100, None).unwrap());
        limiter.memory_grow_failed(wasmtime::Error::msg("no pages")).unwrap();
        assert!(limiter.memory_growing(0, 40, None).unwrap(), "the failed growth freed its share");
        assert!(!limiter.memory_growing(60, 61, None).unwrap());
        limiter.memory_grow_failed(wasmtime::Error::msg("denied")).unwrap();
        assert!(!limiter.memory_growing(60, 61, None).unwrap(), "a denial frees nothing");
    }
}
