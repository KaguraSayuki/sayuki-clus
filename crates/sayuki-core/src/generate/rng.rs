// Gentor and genmer need reproducible pseudo-random choices for tests,
// reports, and user debugging. Use a tiny fixed algorithm here instead of
// depending on the platform RNG or adding a public random-number dependency;
// changing this sequence would change seeded generator output and should be
// treated as a user-visible compatibility break.
pub(super) struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    pub(super) fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        };
        Self { state }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    pub(super) fn next_usize(&mut self, upper: usize) -> usize {
        (self.next_u64() % upper as u64) as usize
    }

    pub(super) fn next_f64(&mut self) -> f64 {
        let value = self.next_u64() >> 11;
        value as f64 / ((1u64 << 53) as f64)
    }

    pub(super) fn next_range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.next_f64()
    }
}
