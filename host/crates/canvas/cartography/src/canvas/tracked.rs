use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_EDIT: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Default)]
pub(crate) struct Tracked<T> {
    value: T,
    edits: u64,
}

impl<T> Tracked<T> {
    pub(crate) fn edits(&self) -> u64 {
        self.edits
    }

    pub(crate) fn uncounted(&mut self) -> &mut T {
        &mut self.value
    }
}

impl<T> From<T> for Tracked<T> {
    fn from(value: T) -> Self {
        Self {
            value,
            edits: NEXT_EDIT.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl<T: PartialEq> Tracked<T> {
    pub(crate) fn set(&mut self, value: T) -> bool {
        let changed = self.value != value;
        if changed {
            **self = value;
        }
        changed
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.edits = NEXT_EDIT.fetch_add(1, Ordering::Relaxed);
        &mut self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_write_moves_the_count_and_no_two_values_share_one() {
        let mut held: Tracked<Vec<u32>> = Tracked::default();
        assert!(held.is_empty());
        assert_eq!(held.edits(), 0);
        held.push(1);
        let first = held.edits();
        assert_eq!(held.len(), 1);
        assert_eq!(held.edits(), first);
        *held = vec![2, 3];
        assert!(held.edits() > first);
        let before = held.edits();
        assert!(!held.set(vec![2, 3]));
        assert_eq!(held.edits(), before);
        assert!(held.set(vec![5]));
        assert!(held.edits() > before);
        let replaced = std::mem::take(&mut held);
        held.push(4);
        assert!(held.edits() > replaced.edits());
        assert!(Tracked::from(1).edits() > held.edits());
        let before = held.edits();
        held.uncounted().push(6);
        assert_eq!((held.edits(), held.len()), (before, 2));
    }
}
