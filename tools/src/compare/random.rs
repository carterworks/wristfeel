//! Random numbers that are the same on every machine for the same seed.

const STEP: u64 = 0x9E37_79B9_7F4A_7C15;

/// SplitMix64's output function.
pub fn mix(value: u64) -> u64 {
    let value = value.wrapping_add(STEP);
    let value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

pub struct Random(u64);

impl Random {
    /// The numbers for one `purpose` in one state.
    pub fn new(seed: u64, state: u64, purpose: u64) -> Random {
        Random(mix(seed ^ mix(state ^ purpose)))
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(STEP);
        mix(self.0)
    }

    pub fn word(&mut self) -> u32 {
        self.next() as u32
    }

    pub fn flip(&mut self) -> bool {
        self.next() & 1 != 0
    }

    pub fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    /// One of the numbers worth trying, or zero.
    pub fn one_of(&mut self, pool: &[u32]) -> u32 {
        let pick = self.next();
        if pick & 3 == 0 || pool.is_empty() {
            return 0;
        }
        pool[((pick >> 8) % pool.len() as u64) as usize]
    }
}
