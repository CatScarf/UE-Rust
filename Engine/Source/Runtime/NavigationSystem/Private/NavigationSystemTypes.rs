use ue_core::transform::{FTransform, FVector};

/// Traversal direction for an off-mesh navigation link matching UE 6 ENavLinkDirection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ENavLinkDirection {
    #[default]
    BothWays = 0,
    LeftToRight = 1,
    RightToLeft = 2,
}

/// Runtime navigation data generation mode matching UE 6 ERuntimeGenerationType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERuntimeGenerationType {
    #[default]
    Static = 0,
    DynamicModifiersOnly = 1,
    Dynamic = 2,
    LegacyGeneration = 3,
}

/// Axis-aligned 3D bounding box used across NavigationSystem spatial structures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FNavBox {
    pub min: FVector,
    pub max: FVector,
    pub is_valid: bool,
}

impl Default for FNavBox {
    /// Construct an empty invalid navigation bounding box.
    fn default() -> Self {
        Self {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
            is_valid: false,
        }
    }
}

impl FNavBox {
    /// Construct a valid box from `min` and `max` corners.
    pub fn new(min: FVector, max: FVector) -> Self {
        Self {
            min,
            max,
            is_valid: true,
        }
    }

    /// Expand this box to contain `point`.
    pub fn contain_point(&mut self, point: FVector) {
        if !self.is_valid {
            self.min = point;
            self.max = point;
            self.is_valid = true;
            return;
        }
        for i in 0..3 {
            self.min[i] = self.min[i].min(point[i]);
            self.max[i] = self.max[i].max(point[i]);
        }
    }

    /// Expand this box to contain `other` when `other` is valid.
    pub fn contain_box(&mut self, other: &Self) {
        if other.is_valid {
            self.contain_point(other.min);
            self.contain_point(other.max);
        }
    }

    /// Return true when this box intersects `other`.
    pub fn intersects(&self, other: &Self) -> bool {
        if !self.is_valid || !other.is_valid {
            return false;
        }
        self.min[0] <= other.max[0]
            && self.max[0] >= other.min[0]
            && self.min[1] <= other.max[1]
            && self.max[1] >= other.min[1]
            && self.min[2] <= other.max[2]
            && self.max[2] >= other.min[2]
    }

    /// Return the geometric center of this box.
    pub fn center(&self) -> FVector {
        if !self.is_valid {
            return [0.0; 3];
        }
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }

    /// Return half-extents of this box.
    pub fn extent(&self) -> FVector {
        if !self.is_valid {
            return [0.0; 3];
        }
        [
            0.5 * (self.max[0] - self.min[0]),
            0.5 * (self.max[1] - self.min[1]),
            0.5 * (self.max[2] - self.min[2]),
        ]
    }
}

/// Bitmask identifying which navigation agents an area or modifier supports matching UE 6 FNavAgentSelector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FNavAgentSelector {
    pub packed_bits: u32,
    pub initialized: bool,
}

impl Default for FNavAgentSelector {
    /// Default selector enables all 32 agent bits.
    fn default() -> Self {
        Self {
            packed_bits: u32::MAX,
            initialized: false,
        }
    }
}

impl FNavAgentSelector {
    /// Mark this selector initialized.
    pub fn mark_initialized(&mut self) {
        self.initialized = true;
    }

    /// Return true when agent slot `agent_index` (`0..32`) is supported.
    pub fn supports_agent(&self, agent_index: usize) -> bool {
        agent_index < 32 && (self.packed_bits & (1u32 << agent_index)) != 0
    }
}

/// Agent navigation physical dimensions matching UE 6 FNavAgentProperties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FNavAgentProperties {
    pub agent_radius: f32,
    pub agent_height: f32,
    pub agent_step_height: f32,
    pub nav_walking_search_height_scale: f32,
}

impl Default for FNavAgentProperties {
    /// Construct default UE 6 agent properties.
    fn default() -> Self {
        Self {
            agent_radius: 34.0,
            agent_height: 144.0,
            agent_step_height: 35.0,
            nav_walking_search_height_scale: 0.5,
        }
    }
}

/// Point-to-point off-mesh navigation link matching UE 6 FNavigationLink.
#[derive(Debug, Clone, PartialEq)]
pub struct FNavigationLink {
    pub left: FVector,
    pub right: FVector,
    pub direction: ENavLinkDirection,
    pub snap_radius: f32,
    pub snap_height: f32,
    pub max_fall_down_length: f32,
    pub left_project_height: f32,
    pub area_class_name: String,
    pub supported_agents: FNavAgentSelector,
}

impl Default for FNavigationLink {
    /// Construct a bidirectional default navigation link.
    fn default() -> Self {
        Self {
            left: [0.0, -50.0, 0.0],
            right: [0.0, 50.0, 0.0],
            direction: ENavLinkDirection::BothWays,
            snap_radius: 30.0,
            snap_height: 50.0,
            max_fall_down_length: 1000.0,
            left_project_height: 0.0,
            area_class_name: "NavArea_Default".to_string(),
            supported_agents: FNavAgentSelector::default(),
        }
    }
}

/// Segment-to-segment off-mesh navigation link matching UE 6 FNavigationSegmentLink.
#[derive(Debug, Clone, PartialEq)]
pub struct FNavigationSegmentLink {
    pub left_start: FVector,
    pub left_end: FVector,
    pub right_start: FVector,
    pub right_end: FVector,
    pub direction: ENavLinkDirection,
    pub area_class_name: String,
    pub supported_agents: FNavAgentSelector,
}

impl Default for FNavigationSegmentLink {
    /// Construct a default bidirectional segment link.
    fn default() -> Self {
        Self {
            left_start: [-50.0, -50.0, 0.0],
            left_end: [50.0, -50.0, 0.0],
            right_start: [-50.0, 50.0, 0.0],
            right_end: [50.0, 50.0, 0.0],
            direction: ENavLinkDirection::BothWays,
            area_class_name: "NavArea_Default".to_string(),
            supported_agents: FNavAgentSelector::default(),
        }
    }
}

/// Owner transform context for link processing matching UE 6 NavigationHelper::FNavLinkOwnerData.
#[derive(Debug, Clone, Copy)]
pub struct FNavLinkOwnerData {
    pub owner_id: u64,
    pub link_to_world: FTransform,
}

impl Default for FNavLinkOwnerData {
    /// Construct an identity link owner transform.
    fn default() -> Self {
        Self {
            owner_id: 0,
            link_to_world: FTransform::identity(),
        }
    }
}

/// Off-mesh simple link modifier bundle matching UE 6 FSimpleLinkNavModifier.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FSimpleLinkNavModifier {
    pub links: Vec<FNavigationLink>,
    pub segment_links: Vec<FNavigationSegmentLink>,
    pub local_to_world_origin: FVector,
}

/// Area modifier volume entry matching UE 6 FAreaNavModifier.
#[derive(Debug, Clone, PartialEq)]
pub struct FAreaNavModifier {
    pub bounds: FNavBox,
    pub area_class_name: String,
    pub replace_area_class_name: Option<String>,
    pub include_agent_height: bool,
}

/// Aggregated navigation modifiers for an octree element matching UE 6 FCompositeNavModifier.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FCompositeNavModifier {
    pub areas: Vec<FAreaNavModifier>,
    pub simple_links: Vec<FSimpleLinkNavModifier>,
    pub has_meta_areas: bool,
    pub is_per_instance_modifier: bool,
}

impl FCompositeNavModifier {
    /// Add an area modifier to this composite bundle.
    pub fn add_area(&mut self, area: FAreaNavModifier) {
        self.areas.push(area);
    }

    /// Add a simple link modifier to this composite bundle.
    pub fn add_simple_links(&mut self, links: FSimpleLinkNavModifier) {
        self.simple_links.push(links);
    }

    /// Return true when neither area modifiers nor link modifiers are present.
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty() && self.simple_links.is_empty()
    }
}

/// Normalize right-to-left links to left-to-right and append to `composite` matching UE 6 DefaultNavLinkProcessorImpl.
pub fn default_nav_link_processor(
    composite: &mut FCompositeNavModifier,
    owner: &FNavLinkOwnerData,
    nav_links: &[FNavigationLink],
) {
    let mut normalized = Vec::with_capacity(nav_links.len());
    for link in nav_links {
        let mut copy = link.clone();
        if copy.direction == ENavLinkDirection::RightToLeft {
            std::mem::swap(&mut copy.left, &mut copy.right);
            copy.direction = ENavLinkDirection::LeftToRight;
        }
        normalized.push(copy);
    }
    composite.add_simple_links(FSimpleLinkNavModifier {
        links: normalized,
        segment_links: Vec::new(),
        local_to_world_origin: owner.link_to_world.translation,
    });
}

/// Normalize right-to-left segment links and append to `composite` matching UE 6 DefaultNavLinkSegmentProcessorImpl.
pub fn default_nav_link_segment_processor(
    composite: &mut FCompositeNavModifier,
    owner: &FNavLinkOwnerData,
    segment_links: &[FNavigationSegmentLink],
) {
    let mut normalized = Vec::with_capacity(segment_links.len());
    for link in segment_links {
        let mut copy = link.clone();
        if copy.direction == ENavLinkDirection::RightToLeft {
            std::mem::swap(&mut copy.left_start, &mut copy.right_start);
            std::mem::swap(&mut copy.left_end, &mut copy.right_end);
            copy.direction = ENavLinkDirection::LeftToRight;
        }
        normalized.push(copy);
    }
    composite.add_simple_links(FSimpleLinkNavModifier {
        links: Vec::new(),
        segment_links: normalized,
        local_to_world_origin: owner.link_to_world.translation,
    });
}

/// Return true when all three coordinates of `location` are finite.
pub fn is_valid_nav_location(location: FVector) -> bool {
    location.iter().all(|c| c.is_finite())
}
