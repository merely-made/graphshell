use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use gemini_protocol::TofuStore;

#[derive(Default)]
struct Pins {
    held: HashMap<String, [u8; 32]>,
    order: VecDeque<String>,
}

pub struct BoundedTrust {
    capacity: usize,
    pins: Mutex<Pins>,
}

impl BoundedTrust {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            pins: Mutex::default(),
        }
    }
}

impl TofuStore for BoundedTrust {
    fn fingerprint(&self, host: &str) -> Option<[u8; 32]> {
        let pins = self.pins.lock().unwrap_or_else(PoisonError::into_inner);
        pins.held.get(host).copied()
    }

    fn pin(&self, host: &str, fingerprint: [u8; 32]) {
        let mut pins = self.pins.lock().unwrap_or_else(PoisonError::into_inner);
        if pins.held.insert(host.to_owned(), fingerprint).is_some() {
            return;
        }
        pins.order.push_back(host.to_owned());
        if pins.order.len() > self.capacity
            && let Some(oldest) = pins.order.pop_front()
        {
            pins.held.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_pin_goes_first_and_repins_do_not_grow_the_store() {
        let trust = BoundedTrust::new(2);
        for (host, print) in [("a", 1), ("a", 2), ("b", 3)] {
            trust.pin(host, [print; 32]);
        }
        assert_eq!(trust.fingerprint("a"), Some([2; 32]));
        trust.pin("c", [4; 32]);
        assert_eq!(trust.fingerprint("a"), None);
        assert_eq!(trust.fingerprint("b"), Some([3; 32]));
        assert_eq!(trust.fingerprint("c"), Some([4; 32]));
    }
}
