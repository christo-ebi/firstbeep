//! A list that forgets its oldest entries instead of growing forever.

use std::collections::VecDeque;
use std::ops::Deref;

/// Reads like a `VecDeque`, oldest entry first.
#[derive(Clone, PartialEq, Debug)]
pub struct Bounded<T> {
    items: VecDeque<T>,
    limit: usize,
    /// Entries forgotten so far. Shown to the user, so nothing vanishes unseen.
    dropped: u64,
}

impl<T> Bounded<T> {
    pub fn new(limit: usize) -> Self {
        Bounded { items: VecDeque::new(), limit: limit.max(1), dropped: 0 }
    }

    pub fn push(&mut self, item: T) {
        if self.items.len() >= self.limit {
            self.items.pop_front();
            self.dropped += 1;
        }
        self.items.push_back(item);
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.items.iter_mut()
    }

    pub fn last(&self) -> Option<&T> {
        self.items.back()
    }

    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.items.back_mut()
    }

    pub fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        self.items.retain(keep);
    }

    pub fn remove(&mut self, index: usize) -> Option<T> {
        self.items.remove(index)
    }
}

impl<T> Deref for Bounded<T> {
    type Target = VecDeque<T>;
    fn deref(&self) -> &VecDeque<T> {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_entries_make_room() {
        let mut list = Bounded::new(3);
        (0..5).for_each(|i| list.push(i));
        assert_eq!((list.iter().copied().collect::<Vec<_>>(), list.dropped()), (vec![2, 3, 4], 2));
    }
}
