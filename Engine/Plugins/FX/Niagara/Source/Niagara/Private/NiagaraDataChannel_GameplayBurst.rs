use crate::niagara_data_channel::UNiagaraDataChannel;
use crate::niagara_data_channel_data::FNiagaraDataChannelData;
use hashbrown::HashMap;

/// Component tag applied to attached GameplayBurst spawned Niagara components (`AttachedComponentTag`).
pub const ATTACHED_COMPONENT_TAG: &str = "NDCGameplayBurst_AttachedFX";

/// Compute integer grid cell coordinates matching `NDCGameplayBurst_Local::GetCellCoords`.
pub fn get_cell_coords(location: [f64; 3], cell_size: [f64; 3]) -> [i64; 3] {
    let inv = [
        if cell_size[0] != 0.0 {
            1.0 / cell_size[0]
        } else {
            0.0
        },
        if cell_size[1] != 0.0 {
            1.0 / cell_size[1]
        } else {
            0.0
        },
        if cell_size[2] != 0.0 {
            1.0 / cell_size[2]
        } else {
            0.0
        },
    ];
    [
        (location[0] * inv[0]).floor() as i64,
        (location[1] * inv[1]).floor() as i64,
        (location[2] * inv[2]).floor() as i64,
    ]
}

/// Owner component snapshot inspected by `FNDCGameplayBurstAttachmentSettings::UseAttachedPathForComponent`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FGameplayBurstComponentInfo {
    pub unique_id: u32,
    pub is_niagara_component: bool,
    pub has_attached_tag: bool,
    pub attach_parent_unique_id: Option<u32>,
    pub class_name: String,
    pub owner_gameplay_tags: Vec<String>,
    pub location: [f64; 3],
    pub bounds_extent: [f64; 3],
    pub is_dynamic_base: bool,
    pub base_velocity: [f64; 3],
    pub attach_parent_velocity: [f64; 3],
    pub is_valid: bool,
}

/// Auto-attachment policy matching `FNDCGameplayBurstAttachmentSettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNDCGameplayBurstAttachmentSettings {
    pub component_types: Vec<String>,
    pub gameplay_tags: Vec<String>,
    pub speed_threshold: f32,
}

impl Default for FNDCGameplayBurstAttachmentSettings {
    /// Construct default attachment settings with negative `speed_threshold` (disabled).
    fn default() -> Self {
        Self {
            component_types: Vec::new(),
            gameplay_tags: Vec::new(),
            speed_threshold: -1.0,
        }
    }
}

impl FNDCGameplayBurstAttachmentSettings {
    /// Decide whether `component` routes to the attached per-owner path (`UseAttachedPathForComponent`).
    pub fn use_attached_path_for_component(
        &self,
        component: Option<&FGameplayBurstComponentInfo>,
        force: bool,
    ) -> bool {
        let Some(comp) = component else {
            return false;
        };
        if force {
            return true;
        }
        if self.component_types.iter().any(|t| t == &comp.class_name) {
            return true;
        }
        if !self.gameplay_tags.is_empty()
            && comp
                .owner_gameplay_tags
                .iter()
                .any(|tag| self.gameplay_tags.contains(tag))
        {
            return true;
        }
        if self.speed_threshold >= 0.0 {
            let thresh_sq = f64::from(self.speed_threshold) * f64::from(self.speed_threshold);
            if comp.is_dynamic_base && vec3_sq_len(comp.base_velocity) >= thresh_sq {
                return true;
            }
            if vec3_sq_len(comp.attach_parent_velocity) >= thresh_sq {
                return true;
            }
        }
        false
    }
}

/// GameplayBurst access context matching `FNDCAccessContext_GameplayBurst`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDCAccessContextGameplayBurst {
    pub owner: Option<FGameplayBurstComponentInfo>,
    pub location: [f64; 3],
    pub override_location: bool,
    pub override_cell_size: bool,
    pub cell_size_override: [f64; 3],
    pub override_bounds_padding: bool,
    pub system_bounds_padding: [f64; 3],
    pub force_attach_to_owning_component: bool,
    pub attached_to_owning_component: bool,
    pub gameplay_tag: String,
}

impl FNDCAccessContextGameplayBurst {
    /// Return effective location matching `FNDCAccessContext_GameplayBurst::GetLocation`.
    pub fn get_location(&self) -> [f64; 3] {
        if self.override_location {
            self.location
        } else if let Some(owner) = &self.owner {
            owner.location
        } else {
            self.location
        }
    }
}

/// Routing key emitted by `UNiagaraDataChannelHandler_GameplayBurst::GenerateKey`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FNDCGameplayBurstKey {
    pub flags: u8,
    pub attached_owner_id: Option<u32>,
    pub cell_coord: [i64; 3],
    pub cell_size_override_bits: Option<[u64; 3]>,
    pub gameplay_tag: String,
}

/// Spawned entry record matching `FNDCMapEntry_GameplayBurst`.
pub struct FNDCMapEntryGameplayBurst {
    pub attached_owner_id: Option<u32>,
    pub attach_component_valid: bool,
    pub spawned_center: [f64; 3],
    pub spawned_extents: [f64; 3],
    pub spawned_tags: Vec<String>,
    pub data: FNiagaraDataChannelData,
}

impl FNDCMapEntryGameplayBurst {
    /// Validate entry liveness on frame start matching `FNDCMapEntry_GameplayBurst::BeginFrame`.
    pub fn begin_frame(&self) -> bool {
        self.attached_owner_id.is_none() || self.attach_component_valid
    }

    /// Clear attached component tags on reset matching `FNDCMapEntry_GameplayBurst::Reset`.
    pub fn reset(&mut self) {
        if self.attached_owner_id.is_some() {
            self.spawned_tags.retain(|t| t != ATTACHED_COMPONENT_TAG);
        }
        self.attached_owner_id = None;
        self.data.reset();
    }
}

/// World-grid / per-owner GameplayBurst handler matching `UNiagaraDataChannelHandler_GameplayBurst`.
pub struct UNiagaraDataChannelHandlerGameplayBurst {
    pub channel: UNiagaraDataChannel,
    pub default_cell_size: [f64; 3],
    pub default_system_bounds_padding: [f64; 3],
    pub attachment_settings: FNDCGameplayBurstAttachmentSettings,
    pub entries: HashMap<FNDCGameplayBurstKey, FNDCMapEntryGameplayBurst>,
}

impl UNiagaraDataChannelHandlerGameplayBurst {
    /// Construct handler with UE 6 default 2500-unit grid cell size.
    pub fn new(channel: UNiagaraDataChannel) -> Self {
        Self {
            channel,
            default_cell_size: [2500.0, 2500.0, 2500.0],
            default_system_bounds_padding: [100.0, 100.0, 100.0],
            attachment_settings: FNDCGameplayBurstAttachmentSettings::default(),
            entries: HashMap::new(),
        }
    }

    /// Compute bucket key and set `context.attached_to_owning_component` (`GenerateKey`).
    pub fn generate_key(
        &self,
        context: &mut FNDCAccessContextGameplayBurst,
    ) -> FNDCGameplayBurstKey {
        let mut use_attached_path = false;
        let mut resolved_owner_id = None;

        if let Some(comp) = &context.owner {
            if comp.has_attached_tag {
                resolved_owner_id = comp.attach_parent_unique_id;
                use_attached_path = resolved_owner_id.is_some();
            } else {
                use_attached_path = self.attachment_settings.use_attached_path_for_component(
                    Some(comp),
                    context.force_attach_to_owning_component,
                );
                if use_attached_path {
                    resolved_owner_id = if comp.is_niagara_component {
                        comp.attach_parent_unique_id.or(Some(comp.unique_id))
                    } else {
                        Some(comp.unique_id)
                    };
                }
            }
        }

        context.attached_to_owning_component = use_attached_path;
        let mut flags = u8::from(use_attached_path);

        if use_attached_path {
            FNDCGameplayBurstKey {
                flags,
                attached_owner_id: resolved_owner_id,
                cell_coord: [0, 0, 0],
                cell_size_override_bits: None,
                gameplay_tag: String::new(),
            }
        } else {
            if context.override_cell_size {
                flags |= 1 << 1;
            }
            let loc = context.get_location();
            let cell_size = if context.override_cell_size {
                context.cell_size_override
            } else {
                self.default_cell_size
            };
            let cell_coord = get_cell_coords(loc, cell_size);
            let override_bits = context.override_cell_size.then_some([
                context.cell_size_override[0].to_bits(),
                context.cell_size_override[1].to_bits(),
                context.cell_size_override[2].to_bits(),
            ]);
            FNDCGameplayBurstKey {
                flags,
                attached_owner_id: None,
                cell_coord,
                cell_size_override_bits: override_bits,
                gameplay_tag: context.gameplay_tag.clone(),
            }
        }
    }

    /// Find or create the bucket entry for `context` matching `FindData` + `FNDCMapEntry_GameplayBurst::Init`.
    pub fn find_or_create_entry(
        &mut self,
        context: &mut FNDCAccessContextGameplayBurst,
    ) -> (FNDCGameplayBurstKey, &mut FNDCMapEntryGameplayBurst) {
        let key = self.generate_key(context);
        let padding = if context.override_bounds_padding {
            context.system_bounds_padding
        } else {
            self.default_system_bounds_padding
        };
        let channel = &self.channel;
        let default_cell_size = self.default_cell_size;
        let entry = self.entries.entry(key.clone()).or_insert_with(|| {
            if context.attached_to_owning_component {
                let owner = context.owner.as_ref();
                let center = owner.map_or([0.0; 3], |o| o.location);
                let ext = owner.map_or([0.0; 3], |o| o.bounds_extent);
                FNDCMapEntryGameplayBurst {
                    attached_owner_id: key.attached_owner_id,
                    attach_component_valid: owner.is_none_or(|o| o.is_valid),
                    spawned_center: center,
                    spawned_extents: [
                        ext[0] + padding[0],
                        ext[1] + padding[1],
                        ext[2] + padding[2],
                    ],
                    spawned_tags: vec![ATTACHED_COMPONENT_TAG.to_string()],
                    data: FNiagaraDataChannelData::init(channel, false),
                }
            } else {
                let cell_size = if context.override_cell_size {
                    context.cell_size_override
                } else {
                    default_cell_size
                };
                let half = [cell_size[0] * 0.5, cell_size[1] * 0.5, cell_size[2] * 0.5];
                let center = [
                    key.cell_coord[0] as f64 * cell_size[0] + half[0],
                    key.cell_coord[1] as f64 * cell_size[1] + half[1],
                    key.cell_coord[2] as f64 * cell_size[2] + half[2],
                ];
                FNDCMapEntryGameplayBurst {
                    attached_owner_id: None,
                    attach_component_valid: true,
                    spawned_center: center,
                    spawned_extents: [
                        half[0] + padding[0],
                        half[1] + padding[1],
                        half[2] + padding[2],
                    ],
                    spawned_tags: Vec::new(),
                    data: FNiagaraDataChannelData::init(channel, false),
                }
            }
        });
        (key, entry)
    }
}

/// Squared Euclidean length of a 3D vector.
fn vec3_sq_len(v: [f64; 3]) -> f64 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
