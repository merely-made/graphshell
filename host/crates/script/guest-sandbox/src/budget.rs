use std::time::Duration;

use wasmtime::ResourceLimiter;

use crate::WATCHDOG_TICK;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub mem_bytes: usize,
    pub epoch_deadline_ticks: u64,
    pub fuel: u64,
    pub transfer_bytes: usize,
    pub table_elements: usize,
    pub instances: usize,
    pub tables: usize,
    pub memories: usize,
    pub handles: usize,
    pub log_lines: usize,
    pub log_chars: usize,
}

impl Budget {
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
            handles: 256,
            log_lines: 256,
            log_chars: 1024,
        }
    }

    #[must_use]
    pub const fn interactive() -> Self {
        Self {
            epoch_deadline_ticks: 200,
            fuel: 200_000_000_000,
            ..Self::pure()
        }
    }

    #[must_use]
    pub fn deadline(&self) -> Duration {
        let ticks = u32::try_from(self.epoch_deadline_ticks).unwrap_or(u32::MAX);
        WATCHDOG_TICK.saturating_mul(ticks)
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self::pure()
    }
}

pub(crate) struct Limiter {
    budget: Budget,
    memory: usize,
    elements: usize,
    pub(crate) peak_memory: usize,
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
