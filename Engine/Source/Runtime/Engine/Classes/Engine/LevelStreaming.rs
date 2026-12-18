use crate::post_process_volume::FVolumeBounds;
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use ue_core::{archive::FArchive, transform::FTransform};

/// Streaming lifecycle states matching UE's ELevelStreamingState.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ELevelStreamingState {
    Removed,
    #[default]
    Unloaded,
    FailedToLoad,
    Loading,
    LoadedNotVisible,
    MakingVisible,
    LoadedVisible,
    MakingInvisible,
}

/// Desired streaming state transition matching ELevelStreamingTargetState.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ELevelStreamingTargetState {
    #[default]
    Unloaded,
    UnloadedAndRemoved,
    LoadedNotVisible,
    LoadedVisible,
}

/// Level streaming volume usage policy matching UE's EStreamingVolumeUsage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EStreamingVolumeUsage {
    #[default]
    Loading,
    LoadingAndVisibility,
    VisibilityBlockingOnLoad,
    BlockingOnLoad,
    LoadingNotVisible,
}

impl EStreamingVolumeUsage {
    /// Parse a reflected EStreamingVolumeUsage name or ordinal into typed policy.
    pub fn from_tag(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<Self, String> {
        if let [b] = tag.data {
            return Ok(match b {
                1 => Self::LoadingAndVisibility,
                2 => Self::VisibilityBlockingOnLoad,
                3 => Self::BlockingOnLoad,
                4 => Self::LoadingNotVisible,
                _ => Self::Loading,
            });
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("StreamingUsage: {e}"))?;
        Ok(match name.rsplit("::").next().unwrap_or(&name) {
            "SVB_LoadingAndVisibility" => Self::LoadingAndVisibility,
            "SVB_VisibilityBlockingOnLoad" => Self::VisibilityBlockingOnLoad,
            "SVB_BlockingOnLoad" => Self::BlockingOnLoad,
            "SVB_LoadingNotVisible" => Self::LoadingNotVisible,
            _ => Self::Loading,
        })
    }
}

/// Streaming volume box controlling load and visibility of named sublevels.
#[derive(Clone, Debug)]
pub struct ALevelStreamingVolume {
    pub export: i32,
    pub label: String,
    pub streaming_level_names: Vec<String>,
    pub usage: EStreamingVolumeUsage,
    pub editor_previs_only: bool,
    pub disabled: bool,
    pub bounds: Option<FVolumeBounds>,
    pub transform: FTransform,
}

impl ALevelStreamingVolume {
    /// Check whether a world-space viewer point falls inside this volume's OBB.
    pub fn contains_point(&self, point: [f64; 3]) -> bool {
        if self.disabled {
            return false;
        }
        if let Some(bounds) = &self.bounds {
            return bounds.distance([point[0] as f32, point[1] as f32, point[2] as f32]) <= 0.01;
        }
        let delta = [
            (point[0] - self.transform.translation[0]).abs(),
            (point[1] - self.transform.translation[1]).abs(),
            (point[2] - self.transform.translation[2]).abs(),
        ];
        delta[0] <= 100. && delta[1] <= 100. && delta[2] <= 100.
    }

    /// Match a streaming sublevel by package name or short asset leaf name.
    pub fn matches_level(&self, world_asset: &str) -> bool {
        let leaf = world_asset.rsplit('/').next().unwrap_or(world_asset);
        let stem = leaf.split('.').next().unwrap_or(leaf);
        self.streaming_level_names.iter().any(|name| {
            name.eq_ignore_ascii_case(stem)
                || name.eq_ignore_ascii_case(world_asset)
                || name
                    .rsplit('/')
                    .next()
                    .unwrap_or(name)
                    .eq_ignore_ascii_case(stem)
        })
    }
}

/// Sublevel streaming descriptor mirroring ULevelStreaming / Dynamic / AlwaysLoaded.
#[derive(Clone, Debug)]
pub struct ULevelStreaming {
    pub object_name: String,
    pub is_always_loaded: bool,
    pub world_asset: String,
    pub package_name_to_load: String,
    pub level_color: [f32; 4],
    pub level_transform: FTransform,
    pub streaming_priority: i32,
    pub should_be_loaded: bool,
    pub should_be_visible: bool,
    pub editor_streaming_volumes: Vec<i32>,
    pub current_state: ELevelStreamingState,
    pub target_state: ELevelStreamingTargetState,
}

impl Default for ULevelStreaming {
    /// Initialize an unloaded dynamic sublevel descriptor at identity transform.
    fn default() -> Self {
        Self {
            object_name: String::new(),
            is_always_loaded: false,
            world_asset: String::new(),
            package_name_to_load: String::new(),
            level_color: [1.; 4],
            level_transform: FTransform::identity(),
            streaming_priority: 0,
            should_be_loaded: false,
            should_be_visible: false,
            editor_streaming_volumes: Vec::new(),
            current_state: ELevelStreamingState::Unloaded,
            target_state: ELevelStreamingTargetState::Unloaded,
        }
    }
}

impl ULevelStreaming {
    /// Read all ULevelStreaming and ALevelStreamingVolume exports from a map package.
    pub fn read_map_streaming(
        bytes: &[u8],
        package: &FPackage,
    ) -> Result<(Vec<Self>, Vec<ALevelStreamingVolume>), String> {
        let mut levels = Vec::new();
        let mut volumes = Vec::new();
        for (idx, exp) in package.exports.iter().enumerate() {
            let class = package.object(exp.class).unwrap_or("");
            if matches!(
                class,
                "LevelStreamingAlwaysLoaded" | "LevelStreamingDynamic" | "LevelStreamingKismet"
            ) {
                levels.push(Self::read_streaming_entry(bytes, package, exp, class)?);
            } else if class == "LevelStreamingVolume" {
                volumes.push(Self::read_volume(bytes, package, (idx + 1) as i32, exp)?);
            }
        }
        Ok((levels, volumes))
    }

    /// Decode one serialized ULevelStreaming export and its WorldAsset path.
    fn read_streaming_entry(
        bytes: &[u8],
        package: &FPackage,
        export: &FObjectExport,
        class: &str,
    ) -> Result<Self, String> {
        let tags = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("LevelStreaming {}: {e}", export.name))?;
        let is_always_loaded = class == "LevelStreamingAlwaysLoaded";
        let mut entry = Self {
            object_name: export.name.clone(),
            is_always_loaded,
            should_be_loaded: is_always_loaded,
            should_be_visible: is_always_loaded,
            current_state: if is_always_loaded {
                ELevelStreamingState::LoadedVisible
            } else {
                ELevelStreamingState::Unloaded
            },
            target_state: if is_always_loaded {
                ELevelStreamingTargetState::LoadedVisible
            } else {
                ELevelStreamingTargetState::Unloaded
            },
            ..Self::default()
        };
        Self::apply_entry_tags(bytes, package, &tags, &mut entry)?;
        Ok(entry)
    }

    /// Populate WorldAsset, LevelColor, streaming volumes, and initial load flags from tags.
    fn apply_entry_tags(
        bytes: &[u8],
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
        entry: &mut Self,
    ) -> Result<(), String> {
        if let Some(tag) = tags.iter().find(|t| t.name == "WorldAsset") {
            let idx = FArchive::new(tag.data).i32("WorldAsset")?;
            if let Some(path) = package.soft_object_path(bytes, idx)? {
                entry.world_asset = path.package_name.clone();
                entry.package_name_to_load = path.package_name;
            }
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "LevelColor")
            && tag.data.len() >= 16
        {
            entry.level_color = std::array::from_fn(|i| {
                f32::from_le_bytes([
                    tag.data[i * 4],
                    tag.data[i * 4 + 1],
                    tag.data[i * 4 + 2],
                    tag.data[i * 4 + 3],
                ])
            });
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "EditorStreamingVolumes") {
            let mut ar = FArchive::new(tag.data);
            let n = ar.count("EditorStreamingVolumes")?;
            for _ in 0..n {
                let r = ar.i32("StreamingVolume ref")?;
                if r > 0 {
                    entry.editor_streaming_volumes.push(r);
                }
            }
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bShouldBeLoaded") {
            entry.should_be_loaded = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bShouldBeVisible") {
            entry.should_be_visible = tag.flags & 16 != 0;
        }
        Ok(())
    }

    /// Parse one ALevelStreamingVolume actor with its BrushComponent bounds and level names.
    fn read_volume(
        bytes: &[u8],
        package: &FPackage,
        export_id: i32,
        export: &FObjectExport,
    ) -> Result<ALevelStreamingVolume, String> {
        let tags = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("LevelStreamingVolume {}: {e}", export.name))?;
        let mut names = Vec::new();
        if let Some(tag) = tags.iter().find(|t| t.name == "StreamingLevelNames") {
            let mut ar = FArchive::new(tag.data);
            let n = ar.count("StreamingLevelNames")?;
            for _ in 0..n {
                names.push(package.names.resolve(&mut ar)?);
            }
        }
        let usage = match tags.iter().find(|t| t.name == "StreamingUsage") {
            Some(tag) => EStreamingVolumeUsage::from_tag(package, tag)?,
            None => EStreamingVolumeUsage::LoadingAndVisibility,
        };
        let label = tags
            .iter()
            .find(|t| t.name == "ActorLabel")
            .map(|t| FArchive::new(t.data).string())
            .transpose()?
            .unwrap_or_else(|| export.name.clone());
        let root_id = tags
            .iter()
            .find(|t| t.name == "RootComponent")
            .map(|t| FArchive::new(t.data).i32("RootComponent"))
            .transpose()?
            .unwrap_or(0);
        let (transform, bounds) = Self::volume_geometry(bytes, package, root_id)?;
        Ok(ALevelStreamingVolume {
            export: export_id,
            label,
            streaming_level_names: names,
            usage,
            editor_previs_only: tags
                .iter()
                .find(|t| t.name == "bEditorPreVisOnly")
                .is_some_and(|t| t.flags & 16 != 0),
            disabled: tags
                .iter()
                .find(|t| t.name == "bDisabled")
                .is_some_and(|t| t.flags & 16 != 0),
            bounds,
            transform,
        })
    }

    /// Extract transform and BodySetup extents from a streaming volume's BrushComponent.
    fn volume_geometry(
        bytes: &[u8],
        package: &FPackage,
        root_id: i32,
    ) -> Result<(FTransform, Option<FVolumeBounds>), String> {
        if root_id <= 0 {
            return Ok((FTransform::identity(), None));
        }
        let Some(comp) = package.exports.get(root_id as usize - 1) else {
            return Ok((FTransform::identity(), None));
        };
        let fields = FPropertyTag::read(bytes, package, comp)?;
        let (rel, _) = crate::level::ULevel::transform(&fields)?;
        let body = crate::body::UBodySetup::bounds(bytes, package, &fields, "BrushBodySetup")?;
        let bounds = body.map(|b| {
            let (center, dims) = b.world_box(rel);
            FVolumeBounds {
                center,
                orientation: rel.rotation.compose(b.rotation),
                extent: std::array::from_fn(|i| (b.extents[i] * rel.scale[i]).abs()),
                size: dims.into_iter().product(),
            }
        });
        Ok((rel, bounds))
    }

    /// Evaluate LevelStreamingVolumes against camera/player viewpoints and update load/vis state.
    pub fn evaluate_streaming(
        levels: &mut [Self],
        volumes: &[ALevelStreamingVolume],
        view_points: &[[f64; 3]],
    ) {
        for level in levels {
            if level.is_always_loaded {
                level.should_be_loaded = true;
                level.should_be_visible = true;
                level.current_state = ELevelStreamingState::LoadedVisible;
                level.target_state = ELevelStreamingTargetState::LoadedVisible;
                continue;
            }
            let (mut req_load, mut req_vis) = (false, false);
            for vol in volumes {
                let bound = level.editor_streaming_volumes.contains(&vol.export)
                    || vol.matches_level(&level.world_asset);
                if !bound || vol.editor_previs_only {
                    continue;
                }
                if view_points.iter().any(|&pt| vol.contains_point(pt)) {
                    match vol.usage {
                        EStreamingVolumeUsage::Loading
                        | EStreamingVolumeUsage::LoadingNotVisible => {
                            req_load = true;
                        }
                        EStreamingVolumeUsage::LoadingAndVisibility => {
                            req_load = true;
                            req_vis = true;
                        }
                        EStreamingVolumeUsage::VisibilityBlockingOnLoad => req_vis = true,
                        EStreamingVolumeUsage::BlockingOnLoad => req_load = true,
                    }
                }
            }
            level.should_be_loaded = req_load;
            level.should_be_visible = req_vis;
            level.current_state = match (req_load, req_vis) {
                (true, true) => ELevelStreamingState::LoadedVisible,
                (true, false) => ELevelStreamingState::LoadedNotVisible,
                _ => ELevelStreamingState::Unloaded,
            };
        }
    }

    /// Programmatically mark a named sublevel loaded/visible (LoadStreamLevel).
    pub fn load_stream_level(levels: &mut [Self], level_name: &str, visible: bool) -> bool {
        let norm = level_name.rsplit('/').next().unwrap_or(level_name);
        let Some(entry) = levels.iter_mut().find(|l| {
            let w = l.world_asset.rsplit('/').next().unwrap_or(&l.world_asset);
            w.eq_ignore_ascii_case(norm) || l.world_asset.eq_ignore_ascii_case(level_name)
        }) else {
            return false;
        };
        entry.should_be_loaded = true;
        entry.should_be_visible = visible;
        entry.current_state = if visible {
            ELevelStreamingState::LoadedVisible
        } else {
            ELevelStreamingState::LoadedNotVisible
        };
        entry.target_state = if visible {
            ELevelStreamingTargetState::LoadedVisible
        } else {
            ELevelStreamingTargetState::LoadedNotVisible
        };
        true
    }
}
