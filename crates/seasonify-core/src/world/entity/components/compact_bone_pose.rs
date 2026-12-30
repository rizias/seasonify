use super::*;

impl CompactBonePose {
    pub const IDENTITY: Self = Self {
        offset_dip: [0.0, 0.0],
        rotation_deg: 0.0,
        scale_milli: [1000, 1000],
    };

    pub fn new(offset_dip: [f32; 2], rotation_deg: f32, scale: [f32; 2]) -> Self {
        Self {
            offset_dip,
            rotation_deg,
            scale_milli: [encode_scale_milli(scale[0]), encode_scale_milli(scale[1])],
        }
    }

    pub fn scale(&self) -> [f32; 2] {
        [
            f32::from(self.scale_milli[0]) / 1000.0,
            f32::from(self.scale_milli[1]) / 1000.0,
        ]
    }
}

impl Default for CompactBonePose {
    fn default() -> Self {
        Self::IDENTITY
    }
}

fn encode_scale_milli(scale: f32) -> i16 {
    if scale == 1.0 || !scale.is_finite() {
        return 1000;
    }
    let milli = (scale * 1000.0).round();
    milli.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseBuf {
    pub bones: [CompactBonePose; MAX_RIG_BONES],
    pub bone_alpha: [u8; MAX_RIG_BONES],
    pub(crate) sampled: u32,
    pub sprite_col: u16,
    pub sprite_row: u16,
}

impl PoseBuf {
    pub const IDENTITY: Self = Self {
        bones: [CompactBonePose::IDENTITY; MAX_RIG_BONES],
        bone_alpha: [255; MAX_RIG_BONES],
        sampled: 0,
        sprite_col: 0,
        sprite_row: 0,
    };

    pub fn reset(&mut self) {
        *self = Self::IDENTITY;
    }
}

impl Default for PoseBuf {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum PoseSample {
    #[default]
    Identity,
    Idle {
        phase: f32,
    },
    Clip {
        id: ClipId,
        time: f32,
        travel: Option<f32>,
        emergence: Option<f32>,
        anchored: Option<(u8, f32)>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimState {
    pub slot: AnimSlot,
    pub clip: ClipId,
    pub t: f32,
    pub(crate) sample: PoseSample,
    pub(crate) bone_offsets: [[f32; 2]; MAX_RIG_BONES],
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            slot: AnimSlot::Idle,
            clip: ClipId(0),
            t: 0.0,
            sample: PoseSample::Identity,
            bone_offsets: [[0.0; 2]; MAX_RIG_BONES],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifeState {
    pub age_sec: f64,
    pub stage_t: f32,
    pub hp: f32,
    pub charge_t: f32,
    pub ttl: Option<f32>,
    pub stage: u8,
    pub charges: u8,
}

impl Default for LifeState {
    fn default() -> Self {
        Self {
            age_sec: 0.0,
            stage_t: 0.0,
            hp: 1.0,
            charge_t: 0.0,
            ttl: None,
            stage: 0,
            charges: 0,
        }
    }
}

const fn mask_contains(words: &[u64; MASK_WORDS], idx: usize) -> bool {
    let word = idx >> 6;
    if word >= MASK_WORDS {
        return false;
    }
    (words[word] & (1u64 << (idx & 63))) != 0
}

fn mask_insert(words: &mut [u64; MASK_WORDS], idx: usize) {
    let word = idx >> 6;
    if word < MASK_WORDS {
        words[word] |= 1u64 << (idx & 63);
    }
}

fn mask_remove(words: &mut [u64; MASK_WORDS], idx: usize) {
    let word = idx >> 6;
    if word < MASK_WORDS {
        words[word] &= !(1u64 << (idx & 63));
    }
}

const fn mask_intersects(a: &[u64; MASK_WORDS], b: &[u64; MASK_WORDS]) -> bool {
    ((a[0] & b[0]) | (a[1] & b[1]) | (a[2] & b[2]) | (a[3] & b[3])) != 0
}

const fn mask_contains_all(a: &[u64; MASK_WORDS], b: &[u64; MASK_WORDS]) -> bool {
    (a[0] & b[0]) == b[0] && (a[1] & b[1]) == b[1] && (a[2] & b[2]) == b[2] && (a[3] & b[3]) == b[3]
}

const fn mask_count(words: &[u64; MASK_WORDS]) -> u32 {
    words[0].count_ones() + words[1].count_ones() + words[2].count_ones() + words[3].count_ones()
}

const fn mask_is_empty(words: &[u64; MASK_WORDS]) -> bool {
    (words[0] | words[1] | words[2] | words[3]) == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PartMask(pub [u64; MASK_WORDS]);

impl PartMask {
    pub const EMPTY: Self = Self([0; MASK_WORDS]);

    pub fn insert(&mut self, idx: usize) {
        mask_insert(&mut self.0, idx);
    }

    pub fn remove(&mut self, idx: usize) {
        mask_remove(&mut self.0, idx);
    }

    pub const fn contains(&self, idx: usize) -> bool {
        mask_contains(&self.0, idx)
    }

    pub const fn intersects(&self, other: &Self) -> bool {
        mask_intersects(&self.0, &other.0)
    }

    pub const fn contains_all(&self, other: &Self) -> bool {
        mask_contains_all(&self.0, &other.0)
    }

    pub const fn count(&self) -> u32 {
        mask_count(&self.0)
    }

    pub const fn is_empty(&self) -> bool {
        mask_is_empty(&self.0)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub struct TagMask(pub [u64; MASK_WORDS]);

impl TagMask {
    pub const EMPTY: Self = Self([0; MASK_WORDS]);

    pub fn from_tags(tags: &[TagId]) -> Self {
        let mut mask = Self::EMPTY;
        for &tag in tags {
            mask.insert_tag(tag);
        }
        mask
    }

    pub fn insert(&mut self, idx: usize) {
        mask_insert(&mut self.0, idx);
    }

    pub fn remove(&mut self, idx: usize) {
        mask_remove(&mut self.0, idx);
    }

    pub const fn contains(&self, idx: usize) -> bool {
        mask_contains(&self.0, idx)
    }

    pub fn insert_tag(&mut self, tag: TagId) {
        self.insert(usize::from(tag.0));
    }

    pub fn remove_tag(&mut self, tag: TagId) {
        self.remove(usize::from(tag.0));
    }

    pub const fn contains_tag(&self, tag: TagId) -> bool {
        self.contains(tag.0 as usize)
    }

    pub const fn intersects(&self, other: &Self) -> bool {
        mask_intersects(&self.0, &other.0)
    }

    pub const fn contains_all(&self, other: &Self) -> bool {
        mask_contains_all(&self.0, &other.0)
    }

    pub const fn count(&self) -> u32 {
        mask_count(&self.0)
    }

    pub const fn is_empty(&self) -> bool {
        mask_is_empty(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConstructionClock {
    pub cooldown: f32,
    pub settle: f32,
    pub wave: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ConstructionMotion {
    #[default]
    None,
    Building,
    Rolling,
    Climbing,
    Sliding,
    Descending,
    Carried,
    Attached,
    Retained {
        fragile: bool,
    },
    Loose {
        fragile: bool,
    },
    Swept,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AssemblyState {
    pub motion: ConstructionMotion,
    pub filled: PartMask,
    pub parent: Option<EntityInstanceId>,
    pub parent_part: u8,
    pub socket_occupancy: [u8; MAX_ENTITY_SOCKETS],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Genome {
    pub size_mul: f32,
    pub tempo_mul: f32,
    pub appetite: f32,
    pub boldness: f32,
}

impl Genome {
    pub const UNIT: Self = Self {
        size_mul: 1.0,
        tempo_mul: 1.0,
        appetite: 1.0,
        boldness: 1.0,
    };

    pub fn from_ranges(ranges: &GenomeRanges, rng: &mut SplitMix64) -> Self {
        Self {
            size_mul: rng.range_f32(ranges.size_jitter[0], ranges.size_jitter[1]),
            tempo_mul: rng.range_f32(ranges.tempo_range[0], ranges.tempo_range[1]),
            appetite: rng.range_f32(ranges.appetite_range[0], ranges.appetite_range[1]),
            boldness: rng.range_f32(ranges.boldness_range[0], ranges.boldness_range[1]),
        }
    }
}

impl Default for Genome {
    fn default() -> Self {
        Self::UNIT
    }
}

pub(super) const fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(MIX_C1);
    z = (z ^ (z >> 27)).wrapping_mul(MIX_C2);
    z ^ (z >> 31)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    pub(super) state: u64,
}
