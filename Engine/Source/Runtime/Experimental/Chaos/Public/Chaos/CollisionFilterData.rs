/// Collision filter flag bits stored in the low twenty bits of filter word three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EFilterFlags {
    None = 0,
    SimpleCollision = 1,
    ComplexCollision = 2,
    CCD = 4,
    ContactNotify = 8,
    StaticShape = 16,
    ModifyContacts = 32,
    KinematicKinematicPairs = 64,
    All = 255,
}

impl EFilterFlags {
    /// Convert the flag enum into its bit representation.
    pub fn bits(self) -> u32 {
        self as u32
    }
}

/// Legacy four-word collision filter payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FCollisionFilterData {
    pub word0: u32,
    pub word1: u32,
    pub word2: u32,
    pub word3: u32,
}

impl FCollisionFilterData {
    /// Report whether the low three bytes of word three contain a flag.
    pub fn has_flag(&self, flag: EFilterFlags) -> bool {
        (self.word3 & 0xFFFFFF) & flag.bits() != 0
    }
}

/// Query filter kind matching the upstream query type discriminator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EQueryType {
    Channel,
    ObjectType,
}

/// Result of a narrow phase filter test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ENarrowFilterResult {
    None = 0,
    Overlap = 1,
    Block = 2,
}

/// Result of a broad phase filter test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EBroadFilterResult {
    Reject,
    Accept,
}

const NUM_FLAGS_BITS: u32 = 20;
const NUM_COLLISION_CHANNEL_BITS: u32 = 6;
const NUM_MASK_FILTER_BITS: u32 = 6;
const COLLISION_CHANNEL_BITS_OFFSET: u32 = NUM_FLAGS_BITS;
const MASK_FILTER_BITS_OFFSET: u32 = COLLISION_CHANNEL_BITS_OFFSET + NUM_COLLISION_CHANNEL_BITS;
const FILTER_FLAGS_MASK: u32 = (1 << NUM_FLAGS_BITS) - 1;
const COLLISION_CHANNEL_MASK: u32 =
    ((1 << NUM_COLLISION_CHANNEL_BITS) - 1) << COLLISION_CHANNEL_BITS_OFFSET;
const MASK_FILTER_MASK: u32 = ((1 << NUM_MASK_FILTER_BITS) - 1) << MASK_FILTER_BITS_OFFSET;
const LEGACY_COLLISION_CHANNEL_BITS_OFFSET: u32 = 21;
const LEGACY_COLLISION_CHANNEL_MASK: u32 = ((1 << 5) - 1) << LEGACY_COLLISION_CHANNEL_BITS_OFFSET;

/// Read the filter flags from a packed word three value.
fn get_flags(word3: u32) -> EFilterFlags {
    let bits = word3 & FILTER_FLAGS_MASK;
    match bits {
        0 => EFilterFlags::None,
        1 => EFilterFlags::SimpleCollision,
        2 => EFilterFlags::ComplexCollision,
        4 => EFilterFlags::CCD,
        8 => EFilterFlags::ContactNotify,
        16 => EFilterFlags::StaticShape,
        32 => EFilterFlags::ModifyContacts,
        64 => EFilterFlags::KinematicKinematicPairs,
        255 => EFilterFlags::All,
        _ => EFilterFlags::None,
    }
}

/// Replace the filter flag bits inside word three.
fn set_flags_in_word(word3: &mut u32, flags: EFilterFlags) {
    *word3 = (*word3 & !FILTER_FLAGS_MASK) | (flags.bits() & FILTER_FLAGS_MASK);
}

/// Report whether word three carries one flag bit.
fn word_has_flag(word3: u32, flag: EFilterFlags) -> bool {
    (word3 & FILTER_FLAGS_MASK) & flag.bits() != 0
}

/// Extract the collision channel index from word three.
fn get_collision_channel_index(word3: u32) -> u8 {
    ((word3 & COLLISION_CHANNEL_MASK) >> COLLISION_CHANNEL_BITS_OFFSET) as u8
}

/// Replace the collision channel index inside word three.
pub fn set_collision_channel(word3: &mut u32, value: u8) {
    let cleared = *word3 & !COLLISION_CHANNEL_MASK;
    let bits = COLLISION_CHANNEL_MASK & ((value as u32) << COLLISION_CHANNEL_BITS_OFFSET);
    *word3 = cleared | bits;
}

/// Build the single-bit channel mask for a word three channel index.
pub fn get_collision_channel_mask64(word3: u32) -> u64 {
    1_u64 << get_collision_channel_index(word3)
}

/// Extract the six-bit mask filter from word three.
fn get_mask_filter(word3: u32) -> u8 {
    (word3 >> (32 - NUM_MASK_FILTER_BITS)) as u8
}

/// Replace the six-bit mask filter inside word three.
fn set_mask_filter_in_word(word3: &mut u32, mask_filter: u8) {
    let value = (mask_filter as u32) & ((1 << NUM_MASK_FILTER_BITS) - 1);
    *word3 = (*word3 & !MASK_FILTER_MASK) | (value << MASK_FILTER_BITS_OFFSET);
}

/// Convert legacy five-bit channel packing into the new six-bit packing.
pub fn legacy_to_new_word3(legacy: u32) -> u32 {
    let channels = legacy & LEGACY_COLLISION_CHANNEL_MASK;
    let remainder = legacy & !LEGACY_COLLISION_CHANNEL_MASK;
    remainder | (channels >> 1)
}

/// Convert new six-bit channel packing back into legacy five-bit packing.
fn new_to_legacy_word3(word3: u32) -> u32 {
    let channels = word3 & COLLISION_CHANNEL_MASK;
    let remainder = word3 & !LEGACY_COLLISION_CHANNEL_MASK;
    remainder | ((channels << 1) & LEGACY_COLLISION_CHANNEL_MASK)
}

/// Filter data identifying one owner and component instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FInstanceData {
    pub owner_id: u32,
    pub component_id: u32,
}

impl FInstanceData {
    /// Construct instance data from an owner and component identifier.
    pub fn new(owner_id: u32, component_id: u32) -> Self {
        Self {
            owner_id,
            component_id,
        }
    }

    /// Report whether either identifier is present.
    pub fn is_valid(&self) -> bool {
        self.owner_id != 0 || self.component_id != 0
    }

    /// Return the owner identifier.
    pub fn get_owner_id(&self) -> u32 {
        self.owner_id
    }

    /// Replace the owner identifier.
    pub fn set_owner_id(&mut self, owner_id: u32) {
        self.owner_id = owner_id;
    }

    /// Return the component identifier.
    pub fn get_component_id(&self) -> u32 {
        self.component_id
    }

    /// Replace the component identifier.
    pub fn set_component_id(&mut self, component_id: u32) {
        self.component_id = component_id;
    }
}

/// Filter data for one shape instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FShapeFilterData {
    pub block_channels: u64,
    pub overlap_channels: u64,
    pub word3: u32,
}

impl FShapeFilterData {
    /// Construct shape filter data from channel masks and packed word three.
    pub fn new(block_channels: u64, overlap_channels: u64, word3: u32) -> Self {
        Self {
            block_channels,
            overlap_channels,
            word3,
        }
    }

    /// Report whether any block, overlap or flag data is present.
    pub fn is_valid(&self) -> bool {
        self.block_channels != 0 || self.overlap_channels != 0 || self.word3 != 0
    }

    /// Report whether the simulation portions of the filter are present.
    pub fn is_sim_valid(&self) -> bool {
        self.block_channels != 0 || self.word3 != 0
    }

    /// Return the filter flags.
    pub fn get_flags(&self) -> EFilterFlags {
        get_flags(self.word3)
    }

    /// Replace the filter flags.
    pub fn set_flags(&mut self, flags: EFilterFlags) {
        set_flags_in_word(&mut self.word3, flags);
    }

    /// Report whether one filter flag is enabled.
    pub fn has_flag(&self, flag: EFilterFlags) -> bool {
        word_has_flag(self.word3, flag)
    }

    /// Return the mask filter bits.
    pub fn get_mask_filter(&self) -> u8 {
        get_mask_filter(self.word3)
    }

    /// Replace the mask filter bits.
    pub fn set_mask_filter(&mut self, mask_filter: u8) {
        set_mask_filter_in_word(&mut self.word3, mask_filter);
    }

    /// Return the collision channel index.
    pub fn get_collision_channel_index(&self) -> u8 {
        get_collision_channel_index(self.word3)
    }

    /// Replace the collision channel index.
    pub fn set_collision_channel_index(&mut self, channel: u8) {
        set_collision_channel(&mut self.word3, channel);
    }

    /// Return the single-bit collision channel mask.
    pub fn get_collision_channel_mask(&self) -> u64 {
        get_collision_channel_mask64(self.word3)
    }

    /// Report whether one channel index matches the shape channel.
    pub fn is_collision_channel_set(&self, channel: u32) -> bool {
        if channel < 64 {
            self.get_collision_channel_mask() & (1_u64 << channel) != 0
        } else {
            false
        }
    }

    /// Return the block channel mask.
    pub fn get_block_channels(&self) -> u64 {
        self.block_channels
    }

    /// Return the overlap channel mask.
    pub fn get_overlap_channels(&self) -> u64 {
        self.overlap_channels
    }

    /// Return the query block channel mask.
    pub fn get_query_block_channels(&self) -> u64 {
        self.block_channels
    }

    /// Return the query overlap channel mask.
    pub fn get_query_overlap_channels(&self) -> u64 {
        self.overlap_channels
    }

    /// Return the simulation block channel mask.
    pub fn get_sim_block_channels(&self) -> u64 {
        self.block_channels
    }

    /// Test two shape filters for blocking collision.
    pub fn narrow_filter(&self, other: &Self) -> ENarrowFilterResult {
        let channel0 = self.get_collision_channel_mask();
        let channel1 = other.get_collision_channel_mask();
        let block0 = self.get_block_channels();
        let block1 = other.get_block_channels();
        if (channel0 & block1) != 0 && (channel1 & block0) != 0 {
            ENarrowFilterResult::Block
        } else {
            ENarrowFilterResult::None
        }
    }

    /// Return the legacy-compatible packed word three.
    pub fn get_legacy_word3(&self) -> u32 {
        new_to_legacy_word3(self.word3)
    }

    /// Store the shape filter into legacy query and simulation filter payloads.
    pub fn store(&self, query: &mut FCollisionFilterData, sim: &mut FCollisionFilterData) {
        query.word2 = (self.block_channels >> 32) as u32;
        query.word3 = self.block_channels as u32;
        sim.word0 = (self.overlap_channels >> 32) as u32;
        sim.word1 = self.overlap_channels as u32;
        sim.word2 = self.word3;
    }

    /// Load the shape filter from legacy query and simulation payloads.
    pub fn load(&mut self, query: &FCollisionFilterData, sim: &FCollisionFilterData) {
        self.block_channels = ((query.word2 as u64) << 32) | query.word3 as u64;
        self.overlap_channels = ((sim.word0 as u64) << 32) | sim.word1 as u64;
        self.word3 = sim.word2;
    }
}

/// Combined query and simulation channel masks used by broad phase filtering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FShapeUnionFilterData {
    pub query_block_channels: u64,
    pub query_overlap_channels: u64,
    pub sim_block_channels: u64,
    pub sim_channel_mask: u64,
}

impl FShapeUnionFilterData {
    /// Combine one shape filter into the query and simulation unions.
    pub fn combine(
        &mut self,
        shape_filter: &FShapeFilterData,
        query_enabled: bool,
        sim_enabled: bool,
    ) {
        if query_enabled {
            self.query_block_channels |= shape_filter.block_channels;
            self.query_overlap_channels |= shape_filter.overlap_channels;
        }
        if sim_enabled {
            self.sim_block_channels |= shape_filter.block_channels;
            self.sim_channel_mask |= shape_filter.get_collision_channel_mask();
        }
    }

    /// Broad filter two shape unions against each other.
    pub fn broad_filter_union(&self, other: &Self) -> EBroadFilterResult {
        let channel0 = self.sim_channel_mask;
        let channel1 = other.sim_channel_mask;
        let block0 = self.sim_block_channels;
        let block1 = other.sim_block_channels;
        if (channel0 & block1) != 0 && (channel1 & block0) != 0 {
            EBroadFilterResult::Accept
        } else {
            EBroadFilterResult::Reject
        }
    }

    /// Broad filter one shape union against a query filter.
    pub fn broad_filter_query(&self, query: &FQueryFilterData) -> EBroadFilterResult {
        if query.get_query_type() == EQueryType::Channel {
            let query_mask = query.get_collision_channel_mask();
            let combined = self.query_block_channels | self.query_overlap_channels;
            if query_mask & combined != 0 {
                return EBroadFilterResult::Accept;
            }
            EBroadFilterResult::Reject
        } else {
            EBroadFilterResult::Accept
        }
    }
}

/// Query filter payload used by scene queries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FQueryFilterData {
    pub word0: u32,
    pub word1: u64,
    pub word2: u64,
    pub word3: u32,
}

impl FQueryFilterData {
    /// Construct a channel query filter from block, overlap, channel and ignore masks.
    pub fn new_channel(
        block_channels: u64,
        overlap_channels: u64,
        channel_index: u8,
        ignore_mask: u8,
        flags: EFilterFlags,
    ) -> Self {
        let mut word3 = 0;
        set_collision_channel(&mut word3, channel_index);
        set_mask_filter_in_word(&mut word3, ignore_mask);
        set_flags_in_word(&mut word3, flags);
        Self {
            word0: 1,
            word1: block_channels,
            word2: overlap_channels,
            word3,
        }
    }

    /// Construct an object-type query filter.
    pub fn new_object(
        object_types_mask: u64,
        multi_query: bool,
        ignore_mask: u8,
        flags: EFilterFlags,
    ) -> Self {
        let mut word3 = 0;
        set_mask_filter_in_word(&mut word3, ignore_mask);
        set_flags_in_word(&mut word3, flags);
        if multi_query {
            set_collision_channel(&mut word3, 1);
        }
        Self {
            word0: 0,
            word1: object_types_mask,
            word2: 0,
            word3,
        }
    }

    /// Report whether any filter word is populated.
    pub fn is_valid(&self) -> bool {
        self.word0 != 0 || self.word1 != 0 || self.word2 != 0 || self.word3 != 0
    }

    /// Return the query type bit interpretation.
    pub fn get_query_type(&self) -> EQueryType {
        if self.word0 & 1 != 0 {
            EQueryType::Channel
        } else {
            EQueryType::ObjectType
        }
    }

    /// Return the query flags.
    pub fn get_flags(&self) -> EFilterFlags {
        get_flags(self.word3)
    }

    /// Replace the query flags.
    pub fn set_flags(&mut self, flags: EFilterFlags) {
        set_flags_in_word(&mut self.word3, flags);
    }

    /// Report whether one query flag is set.
    pub fn has_flag(&self, flag: EFilterFlags) -> bool {
        word_has_flag(self.word3, flag)
    }

    /// Return the ignore mask filter.
    pub fn get_ignore_mask(&self) -> u8 {
        get_mask_filter(self.word3)
    }

    /// Return the collision channel index.
    pub fn get_collision_channel_index(&self) -> u8 {
        get_collision_channel_index(self.word3)
    }

    /// Return the single-bit collision channel mask.
    pub fn get_collision_channel_mask(&self) -> u64 {
        get_collision_channel_mask64(self.word3)
    }

    /// Report whether a channel index matches the query channel.
    pub fn is_collision_channel_set(&self, channel: u32) -> bool {
        if channel < 64 {
            self.get_collision_channel_mask() & (1_u64 << channel) != 0
        } else {
            false
        }
    }

    /// Return the query block channel mask.
    pub fn get_block_channels(&self) -> u64 {
        self.word1
    }

    /// Return the query overlap channel mask.
    pub fn get_overlap_channels(&self) -> u64 {
        self.word2
    }

    /// Return the object types requested by an object-type query.
    pub fn get_object_types_to_query_mask(&self) -> u64 {
        self.word1
    }

    /// Report whether this object query uses a multi-query.
    pub fn is_multi_query(&self) -> bool {
        self.get_collision_channel_index() != 0
    }

    /// Narrow filter a query against one shape filter.
    pub fn narrow_filter(&self, shape: &FShapeFilterData) -> ENarrowFilterResult {
        if (self.get_ignore_mask() & shape.get_mask_filter()) != 0 {
            return ENarrowFilterResult::None;
        }
        if self.get_query_type() == EQueryType::ObjectType {
            self.object_type_narrow_filter(shape)
        } else {
            self.channel_type_narrow_filter(shape)
        }
    }

    /// Narrow filter using query and shape channel masks.
    fn channel_type_narrow_filter(&self, shape: &FShapeFilterData) -> ENarrowFilterResult {
        let query_channel = self.get_collision_channel_mask();
        let query_block = self.get_block_channels();
        let query_overlap = self.get_overlap_channels();
        let shape_channel = shape.get_collision_channel_mask();
        let shape_block = shape.get_block_channels();
        let shape_overlap = shape.get_overlap_channels();
        let mut querier_hit = ENarrowFilterResult::None;
        let mut shape_hit = ENarrowFilterResult::None;
        if query_channel & shape_block != 0 {
            querier_hit = ENarrowFilterResult::Block;
        } else if query_channel & shape_overlap != 0 {
            querier_hit = ENarrowFilterResult::Overlap;
        }
        if shape_channel & query_block != 0 {
            shape_hit = ENarrowFilterResult::Block;
        } else if shape_channel & query_overlap != 0 {
            shape_hit = ENarrowFilterResult::Overlap;
        }
        querier_hit.min(shape_hit)
    }

    /// Narrow filter using an object type mask against the shape channel.
    fn object_type_narrow_filter(&self, shape: &FShapeFilterData) -> ENarrowFilterResult {
        if shape.get_collision_channel_mask() & self.get_object_types_to_query_mask() != 0 {
            ENarrowFilterResult::Block
        } else {
            ENarrowFilterResult::None
        }
    }
}

/// Combined per-shape filter data and instance data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FCombinedShapeFilterData {
    pub shape_filter_data: FShapeFilterData,
    pub instance_data: FInstanceData,
}

impl FCombinedShapeFilterData {
    /// Construct combined filter data from both parts.
    pub fn new(shape_filter: FShapeFilterData, instance: FInstanceData) -> Self {
        Self {
            shape_filter_data: shape_filter,
            instance_data: instance,
        }
    }

    /// Borrow the instance data.
    pub fn get_instance_data(&self) -> FInstanceData {
        self.instance_data
    }

    /// Replace the instance data.
    pub fn set_instance_data(&mut self, data: FInstanceData) {
        self.instance_data = data;
    }

    /// Borrow the shape filter data.
    pub fn get_shape_filter_data(&self) -> FShapeFilterData {
        self.shape_filter_data
    }

    /// Replace the shape filter data.
    pub fn set_shape_filter_data(&mut self, data: FShapeFilterData) {
        self.shape_filter_data = data;
    }

    /// Report whether either half of the combined data is valid.
    pub fn is_valid(&self) -> bool {
        self.shape_filter_data.is_valid() || self.instance_data.is_valid()
    }

    /// Report whether the simulation half of the shape filter is valid.
    pub fn is_sim_valid(&self) -> bool {
        self.shape_filter_data.is_sim_valid() || self.instance_data.is_valid()
    }
}

/// Build shape filter data from component channel parameters.
#[derive(Clone, Copy, Debug, Default)]
pub struct FShapeFilterBuilder {
    data: FShapeFilterData,
}

impl FShapeFilterBuilder {
    /// Construct a builder from existing shape filter data.
    pub fn new(filter_data: FShapeFilterData) -> Self {
        Self { data: filter_data }
    }

    /// Set the collision channel index.
    pub fn set_collision_channel_index(mut self, channel: u8) -> Self {
        set_collision_channel(&mut self.data.word3, channel);
        self
    }

    /// Replace the block channel mask.
    pub fn set_block_channel_mask(mut self, mask: u64) -> Self {
        self.data.block_channels = mask;
        self
    }

    /// Replace the overlap channel mask.
    pub fn set_overlap_channel_mask(mut self, mask: u64) -> Self {
        self.data.overlap_channels = mask;
        self
    }

    /// Replace the mask filter bits.
    pub fn set_mask_filter(mut self, mask_filter: u8) -> Self {
        set_mask_filter_in_word(&mut self.data.word3, mask_filter);
        self
    }

    /// Replace the filter flags.
    pub fn set_filter_flags(mut self, flags: EFilterFlags) -> Self {
        set_flags_in_word(&mut self.data.word3, flags);
        self
    }

    /// Build the configured shape filter data.
    pub fn build(self) -> FShapeFilterData {
        self.data
    }

    /// Build shape filter data that blocks every channel.
    pub fn build_block_all(flags: EFilterFlags) -> FShapeFilterData {
        FShapeFilterData::new(u64::MAX, 0, flags.bits())
    }
}
