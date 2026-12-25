use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub total: usize,
    pub per_origin: usize,
    pub per_client_per_minute: u32,
    pub clients: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            total: 64,
            per_origin: 4,
            per_client_per_minute: 60,
            clients: 10_000,
        }
    }
}

const MINUTE: Duration = Duration::from_secs(60);

pub struct Admission {
    limits: Limits,
    total: Arc<Semaphore>,
    origins: Arc<Mutex<HashMap<String, usize>>>,
    clients: Mutex<HashMap<String, (Instant, u32)>>,
}

pub struct Permit {
    _total: OwnedSemaphorePermit,
    origins: Arc<Mutex<HashMap<String, usize>>>,
    origin: String,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut origins = lock(&self.origins);
        if let Some(count) = origins.get_mut(&self.origin) {
            *count -= 1;
            if *count == 0 {
                origins.remove(&self.origin);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Admission {
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            total: Arc::new(Semaphore::new(limits.total)),
            origins: Arc::default(),
            clients: Mutex::default(),
        }
    }

    pub fn client(&self, client: &str, now: Instant) -> bool {
        let mut clients = lock(&self.clients);
        if !clients.contains_key(client) && clients.len() >= self.limits.clients {
            clients.retain(|_, (started, _)| now.duration_since(*started) < MINUTE);
            if clients.len() >= self.limits.clients {
                return false;
            }
        }
        let (started, count) = clients.entry(client.to_owned()).or_insert((now, 0));
        if now.duration_since(*started) >= MINUTE {
            (*started, *count) = (now, 0);
        }
        *count = count.saturating_add(1);
        *count <= self.limits.per_client_per_minute
    }

    pub fn read(&self, origin: &str) -> Option<Permit> {
        let total = self.total.clone().try_acquire_owned().ok()?;
        let mut origins = lock(&self.origins);
        let count = origins.entry(origin.to_owned()).or_insert(0);
        if *count >= self.limits.per_origin {
            return None;
        }
        *count += 1;
        Some(Permit {
            _total: total,
            origins: self.origins.clone(),
            origin: origin.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_and_clients_are_bounded_and_released() {
        let admission = Admission::new(Limits {
            total: 3,
            per_origin: 2,
            per_client_per_minute: 2,
            clients: 2,
        });
        let first = admission.read("a").unwrap();
        let _second = admission.read("a").unwrap();
        assert!(admission.read("a").is_none(), "one site cannot take it all");
        let _other = admission.read("b").unwrap();
        assert!(admission.read("c").is_none(), "the total is bounded");
        drop(first);
        assert!(admission.read("a").is_some());

        let now = Instant::now();
        assert!(admission.client("x", now) && admission.client("x", now));
        assert!(!admission.client("x", now));
        assert!(admission.client("y", now));
        assert!(!admission.client("z", now), "the client table is bounded");
        assert!(admission.client("x", now + MINUTE));
        assert!(admission.client("z", now + MINUTE * 3));
    }
}
