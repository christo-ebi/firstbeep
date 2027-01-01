/// Packets and bytes in one step of time.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Amount {
    pub packets: u32,
    pub bytes: u32,
    /// Bytes that are not values.
    pub overhead: u32,
}

/// Amounts for the latest `LEN` steps of time. Older ones are overwritten, so
/// it never grows and adding to it always takes the same time.
#[derive(Clone)]
pub struct Ring {
    steps: Box<[Amount]>,
    /// Number of the newest step that was written.
    newest: u64,
}

impl Ring {
    pub fn new(length: usize) -> Ring {
        Ring { steps: vec![Amount::default(); length.max(1)].into_boxed_slice(), newest: 0 }
    }

    fn place(&self, step: u64) -> usize {
        (step % self.steps.len() as u64) as usize
    }

    pub fn add(&mut self, step: u64, bytes: u32, overhead: u32) {
        let length = self.steps.len() as u64;
        if step > self.newest {
            // Everything in between had no packets.
            for old in self.newest + 1..=step.min(self.newest + length) {
                let place = self.place(old);
                if let Some(amount) = self.steps.get_mut(place) {
                    *amount = Amount::default();
                }
            }
            self.newest = step;
        }
        if step + length <= self.newest {
            return;
        }
        let place = self.place(step);
        if let Some(amount) = self.steps.get_mut(place) {
            amount.packets = amount.packets.saturating_add(1);
            amount.bytes = amount.bytes.saturating_add(bytes);
            amount.overhead = amount.overhead.saturating_add(overhead);
        }
    }

    pub fn get(&self, step: u64) -> Amount {
        if step > self.newest || step + self.steps.len() as u64 <= self.newest {
            return Amount::default();
        }
        self.steps.get(self.place(step)).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_steps_are_forgotten_and_gaps_are_empty() {
        let mut ring = Ring::new(4);
        for step in [10, 10, 11, 13] {
            ring.add(step, 100, 20);
        }
        assert_eq!([10, 11, 12, 13, 14].map(|s| ring.get(s).packets), [2, 1, 0, 1, 0]);
        ring.add(15, 100, 20);
        assert_eq!([11, 12, 13, 14, 15].map(|s| ring.get(s).packets), [0, 0, 1, 0, 1]);
        ring.add(3, 100, 20); // far too late to matter
        ring.add(1_000_000, 1, 0);
        assert_eq!((ring.get(15).packets, ring.get(1_000_000).bytes), (0, 1));
    }
}
