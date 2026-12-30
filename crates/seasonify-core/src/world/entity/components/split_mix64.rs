use super::*;

impl SplitMix64 {
    pub const fn from_raw_state(state: u64) -> Self {
        Self { state }
    }

    pub const fn from_entity_seed(
        world_seed: u64,
        monitor: MonitorInstanceId,
        definition: u64,
        ordinal: u64,
    ) -> Self {
        let local = mix64(mix64(world_seed ^ GOLDEN_GAMMA) ^ monitor.0 as u64);
        Self {
            state: mix64(mix64(local ^ definition) ^ ordinal),
        }
    }

    pub const fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GOLDEN_GAMMA);
        mix64(self.state)
    }

    pub fn next_f32(&mut self) -> f32 {
        let bits24 = (self.next_u64() >> 40) as u32;
        (bits24 as f32) * (1.0 / ((1u32 << 24) as f32))
    }

    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        let t = self.next_f32();
        if !min.is_finite() || !max.is_finite() {
            return 0.0;
        }
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        (lo + (hi - lo) * t).clamp(lo, hi)
    }

    pub fn chance(&mut self, prob: f32) -> bool {
        let sample = self.next_f32();
        if !prob.is_finite() || prob <= 0.0 {
            return false;
        }
        if prob >= 1.0 {
            return true;
        }
        sample < prob
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EntityFlags(pub u8);

impl EntityFlags {
    pub const NONE: Self = Self(0);
    pub const EVICTABLE: Self = Self(1 << 0);
    pub const PERSISTENT: Self = Self(1 << 1);
    pub const NO_BRAIN: Self = Self(1 << 2);
    pub const FROM_PARENT: Self = Self(1 << 3);
    pub const EXITING: Self = Self(1 << 4);
    pub const RESPAWNING: Self = Self(1 << 5);
    pub(crate) const SINKING: Self = Self(1 << 6);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }
}
