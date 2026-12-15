#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FRandomStream {
    initial_seed: i32,
    seed: u32,
}

impl FRandomStream {
    /// Start the sequence using the signed seed's original bit pattern.
    pub const fn new(seed: i32) -> Self {
        Self {
            initial_seed: seed,
            seed: seed as u32,
        }
    }

    /// Restart the sequence without changing its initial seed.
    pub fn reset(&mut self) {
        self.seed = self.initial_seed as u32;
    }

    /// Return the seed used to initialize this stream.
    pub const fn get_initial_seed(&self) -> i32 {
        self.initial_seed
    }

    /// Return the current state without consuming a value.
    pub const fn get_current_seed(&self) -> i32 {
        self.seed as i32
    }

    /// Advance the linear congruential sequence with 32-bit wraparound.
    fn mutate_seed(&mut self) {
        self.seed = self
            .seed
            .wrapping_mul(196_314_165)
            .wrapping_add(907_633_515);
    }

    /// Use the high 23 bits as a mantissa in the half-open unit interval.
    pub fn get_fraction(&mut self) -> f32 {
        self.mutate_seed();
        f32::from_bits(0x3f80_0000 | (self.seed >> 9)) - 1.
    }

    /// Advance the stream once and return the full state word.
    pub fn get_unsigned_int(&mut self) -> u32 {
        self.mutate_seed();
        self.seed
    }
}
