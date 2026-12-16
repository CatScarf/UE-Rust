use std::path::Path;
use ue_core::config::FConfigFile;

/// Layer exposure controls independently of camera settings and quality presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FEyeAdaptationSettings {
    method: u32,
    attenuation: u32,
    influence: u32,
    transition: u32,
}

impl Default for FEyeAdaptationSettings {
    /// Initialize the renderer CVars before reading any project overrides.
    fn default() -> Self {
        Self {
            method: 0,
            attenuation: 0.78_f32.to_bits(),
            influence: 0_f32.to_bits(),
            transition: 1.5_f32.to_bits(),
        }
    }
}

impl FEyeAdaptationSettings {
    /// Apply a configuration layer without partially installing invalid metering controls.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let method = FQualityLevels::number(
            config,
            section,
            "r.AutoExposure.LuminanceMethod",
            self.method,
        )
        .map_err(|e| format!("Select exposure luminance calculation: {e}"))?;
        let attenuation = FQualityLevels::scalar(
            config,
            section,
            "r.EyeAdaptation.LensAttenuation",
            self.attenuation,
        )
        .map_err(|e| format!("Read lens transmission: {e}"))?;
        let influence = FQualityLevels::scalar(
            config,
            section,
            "r.EyeAdaptation.BlackHistogramBucketInfluence",
            self.influence,
        )
        .map_err(|e| format!("Read black histogram weight: {e}"))?;
        let transition = FQualityLevels::scalar(
            config,
            section,
            "r.EyeAdaptation.ExponentialTransitionDistance",
            self.transition,
        )
        .map_err(|e| format!("Read adaptation transition: {e}"))?;
        Ok(Self {
            method,
            attenuation,
            influence,
            transition,
        })
    }

    /// Convert EV100 to the scene white point for the configured lens.
    pub fn luminance_max(self, extended: bool) -> f32 {
        if extended {
            0.78 / f32::from_bits(self.attenuation).max(0.01)
        } else {
            1.
        }
    }

    /// Select uniform, NTSC or linear sRGB working-space luminance.
    pub fn luminance_weights(self) -> [f32; 3] {
        match self.method {
            1 => [0.3, 0.59, 0.11],
            2 => [0.212_639, 0.715_168_7, 0.072_192_32],
            _ => [1. / 3.; 3],
        }
    }

    /// Limit the histogram contribution to one fixed-point vote per pixel.
    pub fn black_influence(self) -> f32 {
        f32::from_bits(self.influence).clamp(0., 1.)
    }

    /// A zero transition selects the linear branch for every nonzero EV error.
    pub fn start_distance(self) -> f32 {
        f32::from_bits(self.transition).max(0.)
    }
}

/// Clipmap allocation and update controls shared across views at a quality level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FGlobalDistanceFieldSettings {
    object_settings: FDistanceFieldObjectSettings,
    pub resolution: u32,
    pub mip_factor: u32,
    pub updates_per_frame: u32,
    pub average_objects_per_cell: u32,
    pub separate_static: bool,
    pub partial_updates: bool,
    pub staggered_updates: bool,
    pub update: bool,
    pub force_full: bool,
    pub recache_streaming: bool,
    pub simple_coverage: bool,
    streaming_min_radius: u32,
    trace: [u32; 5],
    occupancy_ratio: u32,
    min_radius: u32,
    min_voxel_radius: u32,
}

impl Default for FGlobalDistanceFieldSettings {
    /// Initialize the renderer's global distance field console variables.
    fn default() -> Self {
        Self {
            resolution: 252,
            object_settings: Default::default(),
            mip_factor: 4,
            updates_per_frame: 2,
            average_objects_per_cell: 512,
            separate_static: true,
            partial_updates: true,
            staggered_updates: true,
            update: true,
            force_full: false,
            recache_streaming: true,
            simple_coverage: false,
            streaming_min_radius: 4f32.to_bits(),
            trace: [1f32, 0.6, 4., 0.5, 0.9].map(f32::to_bits),
            occupancy_ratio: 0.3f32.to_bits(),
            min_radius: 20.0f32.to_bits(),
            min_voxel_radius: 0.5f32.to_bits(),
        }
    }
}

/// Mesh registration and distance range controls shared by all clipmap levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FDistanceFieldObjectSettings {
    max_object_bounding_radius: u32,
    surface_bias_expand: u32,
    view_distance_scale: u32,
    apply_secondary_scale: bool,
    secondary_scale: u32,
}

impl Default for FDistanceFieldObjectSettings {
    /// Initialize the mesh SDF and cached scalability console defaults.
    fn default() -> Self {
        Self {
            max_object_bounding_radius: 100000f32.to_bits(),
            surface_bias_expand: 0.25f32.to_bits(),
            view_distance_scale: 1f32.to_bits(),
            apply_secondary_scale: false,
            secondary_scale: 1f32.to_bits(),
        }
    }
}

impl FDistanceFieldObjectSettings {
    /// Keep raw values across config layers until the secondary scale has been resolved.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let read = |key: &str, previous| {
            FQualityLevels::scalar(config, section, key, previous)
                .map_err(|e| format!("Read mesh distance field setting {key}: {e}"))
        };
        Ok(Self {
            max_object_bounding_radius: read(
                "r.DistanceFields.MaxObjectBoundingRadius",
                self.max_object_bounding_radius,
            )?,
            surface_bias_expand: read(
                "r.DistanceFields.SurfaceBiasExpand",
                self.surface_bias_expand,
            )?,
            view_distance_scale: read("r.ViewDistanceScale", self.view_distance_scale)?,
            apply_secondary_scale: FQualityLevels::number(
                config,
                section,
                "r.ViewDistanceScale.ApplySecondaryScale",
                u32::from(self.apply_secondary_scale),
            )
            .map_err(|e| format!("Read secondary draw range switch: {e}"))?
                != 0,
            secondary_scale: read("r.ViewDistanceScale.SecondaryScale", self.secondary_scale)?,
        })
    }

    /// Skip the component radius test for groups whose individual instances have separate bounds.
    pub fn includes_bounds(self, count: usize, radius: f64) -> bool {
        count > 1
            || (count == 1 && (radius as f32) < f32::from_bits(self.max_object_bounding_radius))
    }

    /// Apply the secondary distance factor after clamping each scalar independently.
    pub fn view_distance_scale(self) -> f32 {
        let base = f32::from_bits(self.view_distance_scale).max(0.);
        if self.apply_secondary_scale {
            base * f32::from_bits(self.secondary_scale).max(0.)
        } else {
            base
        }
    }

    /// Return the expansion in units of the finest sparse volume voxel.
    pub fn surface_bias_expand(self) -> f32 {
        f32::from_bits(self.surface_bias_expand)
    }
}

impl FGlobalDistanceFieldSettings {
    /// Expose mesh object policy separately from page allocation and streaming settings.
    pub fn object_settings(self) -> FDistanceFieldObjectSettings {
        self.object_settings
    }
    /// Return the radius in voxels for detecting outstanding sparse mip transfers.
    pub fn streaming_min_radius(self) -> f32 {
        f32::from_bits(self.streaming_min_radius)
    }

    /// Layer project and device profile overrides before allocating page resources.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let mut trace = self.trace;
        for (value, name) in trace.iter_mut().zip([
            "CoveredExpandSurfaceScale",
            "NotCoveredExpandSurfaceScale",
            "NotCoveredMinStepScale",
            "DitheredTransparencyStepThreshold",
            "DitheredTransparencyTraceThreshold",
        ]) {
            let key = format!("r.LumenScene.GlobalSDF.{name}");
            *value = FQualityLevels::scalar(config, section, &key, *value)
                .map_err(|e| format!("Read {key}: {e}"))?;
        }
        let result = Self {
            trace,
            object_settings: self
                .object_settings
                .layered(config, section)
                .map_err(|e| format!("Resolve distance field object configuration: {e}"))?,
            streaming_min_radius: FQualityLevels::scalar(
                config,
                section,
                "r.AOGlobalDistanceField.RecacheClipmapsWithPendingStreaming.MinRadiusInVoxels",
                self.streaming_min_radius,
            )
            .map_err(|e| format!("Read global field streaming radius: {e}"))?,
            simple_coverage: FQualityLevels::number(
                config,
                section,
                "r.LumenScene.GlobalSDF.SimpleCoverageBasedExpand",
                u32::from(self.simple_coverage),
            )
            .map_err(|e| format!("Read coverage permutation: {e}"))?
                != 0,
            resolution: FQualityLevels::number(
                config,
                section,
                "r.LumenScene.GlobalSDF.Resolution",
                self.resolution,
            )
            .map_err(|e| format!("Read r.LumenScene.GlobalSDF.Resolution: {e}"))?,
            mip_factor: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceField.MipFactor",
                self.mip_factor,
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceField.MipFactor: {e}"))?,
            updates_per_frame: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceFieldClipmapUpdatesPerFrame",
                self.updates_per_frame,
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceFieldClipmapUpdatesPerFrame: {e}"))?,
            average_objects_per_cell: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceField.AverageCulledObjectsPerCell",
                self.average_objects_per_cell,
            )
            .map_err(|e| {
                format!("Read r.AOGlobalDistanceField.AverageCulledObjectsPerCell: {e}")
            })?,
            separate_static: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceFieldCacheMostlyStaticSeparately",
                u32::from(self.separate_static),
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceFieldCacheMostlyStaticSeparately: {e}"))?
                != 0,
            partial_updates: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceFieldPartialUpdates",
                u32::from(self.partial_updates),
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceFieldPartialUpdates: {e}"))?
                != 0,
            staggered_updates: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceFieldStaggeredUpdates",
                u32::from(self.staggered_updates),
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceFieldStaggeredUpdates: {e}"))?
                != 0,
            update: FQualityLevels::number(
                config,
                section,
                "r.AOUpdateGlobalDistanceField",
                u32::from(self.update),
            )
            .map_err(|e| format!("Read r.AOUpdateGlobalDistanceField: {e}"))?
                != 0,
            force_full: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceFieldForceFullUpdate",
                u32::from(self.force_full),
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceFieldForceFullUpdate: {e}"))?
                != 0,
            recache_streaming: FQualityLevels::number(
                config,
                section,
                "r.AOGlobalDistanceField.RecacheClipmapsWithPendingStreaming",
                u32::from(self.recache_streaming),
            )
            .map_err(|e| {
                format!("Read r.AOGlobalDistanceField.RecacheClipmapsWithPendingStreaming: {e}")
            })? != 0,
            occupancy_ratio: FQualityLevels::scalar(
                config,
                section,
                "r.AOGlobalDistanceField.OccupancyRatio",
                self.occupancy_ratio,
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceField.OccupancyRatio: {e}"))?,
            min_radius: FQualityLevels::scalar(
                config,
                section,
                "r.AOGlobalDistanceField.MinMeshSDFRadius",
                self.min_radius,
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceField.MinMeshSDFRadius: {e}"))?,
            min_voxel_radius: FQualityLevels::scalar(
                config,
                section,
                "r.AOGlobalDistanceField.MinMeshSDFRadiusInVoxels",
                self.min_voxel_radius,
            )
            .map_err(|e| format!("Read r.AOGlobalDistanceField.MinMeshSDFRadiusInVoxels: {e}"))?,
        };
        if result.updates_per_frame == 0 || result.resolution == 0 {
            return Err(format!(
                "Zero global distance field resolution or update count in [{section}]"
            ));
        }
        Ok(result)
    }

    /// Decode the five coverage and transparency controls in shader binding order.
    pub fn trace_parameters(self) -> [f32; 5] {
        self.trace.map(f32::from_bits)
    }

    /// Bound the atlas occupancy fraction independently from the number of virtual pages.
    pub fn occupancy_ratio(self) -> f32 {
        f32::from_bits(self.occupancy_ratio).clamp(0.1, 1.)
    }

    /// Combine the world-space and voxel-relative object cutoffs for this clipmap.
    pub fn min_mesh_sdf_radius(self, voxel_size: f32, fast: bool) -> f32 {
        let world = f32::from_bits(self.min_radius) * if fast { 10. } else { 1. };
        let voxel = f32::from_bits(self.min_voxel_radius) * voxel_size * if fast { 5. } else { 1. };
        world.max(voxel)
    }
}

/// Registered settings shared by ray tracing and Lumen card culling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FLumenSceneViewSettings {
    pub num_clipmaps: u32,
    pub global_distance_field: FGlobalDistanceFieldSettings,
    pub fast_camera: bool,
    pub update_view_origin: bool,
    pub culling_mode: u32,
    pub use_distance_to_box: bool,
    pub use_min_draw_distance: bool,
    clipmap_extent: u32,
    velocity_decay: u32,
    culling_radius: u32,
    culling_angle: u32,
}

impl Default for FLumenSceneViewSettings {
    /// Seed global field and ray tracing options before applying device profiles.
    fn default() -> Self {
        Self {
            num_clipmaps: 4,
            global_distance_field: Default::default(),
            fast_camera: false,
            update_view_origin: true,
            culling_mode: 3,
            use_distance_to_box: true,
            use_min_draw_distance: true,
            clipmap_extent: 2500f32.to_bits(),
            velocity_decay: 0.7f32.to_bits(),
            culling_radius: 30000f32.to_bits(),
            culling_angle: 1f32.to_bits(),
        }
    }
}

impl FLumenSceneViewSettings {
    /// Decode the radius of the innermost Lumen clipmap.
    pub fn clipmap_extent(self) -> f32 {
        f32::from_bits(self.clipmap_extent)
    }

    /// Decode the fraction of accumulated translation retained after one second.
    pub fn velocity_decay(self) -> f32 {
        f32::from_bits(self.velocity_decay)
    }

    /// Read the common near-field distance for hardware tracing and card captures.
    pub fn culling_radius(self) -> f32 {
        f32::from_bits(self.culling_radius)
    }

    /// Return the projected-radius threshold in degrees.
    pub fn culling_angle(self) -> f32 {
        f32::from_bits(self.culling_angle)
    }

    /// Apply view controls at the same precedence as surface cache settings.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let count = |name: &str, value: u32| {
            FQualityLevels::number(config, section, name, value)
                .map_err(|e| format!("Read view setting {name}: {e}"))
        };
        let flag = |name: &str, value: bool| count(name, u32::from(value)).map(|v| v != 0);
        let scalar = |name: &str, value: u32| {
            FQualityLevels::scalar(config, section, name, value)
                .map_err(|e| format!("Read view scalar {name}: {e}"))
        };
        let result = Self {
            num_clipmaps: count("r.AOGlobalDistanceField.NumClipmaps", self.num_clipmaps)?,
            global_distance_field: self
                .global_distance_field
                .layered(config, section)
                .map_err(|e| format!("Read global distance field settings: {e}"))?,
            fast_camera: flag("r.AOGlobalDistanceField.FastCameraMode", self.fast_camera)?,
            update_view_origin: flag("r.LumenScene.UpdateViewOrigin", self.update_view_origin)?,
            culling_mode: count("r.RayTracing.Culling", self.culling_mode)?.min(3),
            use_distance_to_box: flag(
                "r.RayTracing.Culling.UseDistanceToBox",
                self.use_distance_to_box,
            )?,
            use_min_draw_distance: flag(
                "r.RayTracing.Culling.UseMinDrawDistance",
                self.use_min_draw_distance,
            )?,
            clipmap_extent: scalar("r.LumenScene.GlobalSDF.ClipmapExtent", self.clipmap_extent)?,
            velocity_decay: scalar(
                "r.AOGlobalDistanceField.CameraPositionVelocityOffsetDecay",
                self.velocity_decay,
            )?,
            culling_radius: scalar("r.RayTracing.Culling.Radius", self.culling_radius)?,
            culling_angle: scalar("r.RayTracing.Culling.Angle", self.culling_angle)?,
        };
        if result.clipmap_extent() <= 0. || result.velocity_decay() < 0. {
            return Err(format!(
                "Invalid global distance field extent or velocity decay in [{section}]"
            ));
        }
        Ok(result)
    }
}

/// Resolve receiver self-intersection policy separately from the material sidedness.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EAvoidSelfIntersectionsMode {
    Disabled,
    Retrace,
    AnyHit,
    #[default]
    Automatic,
}

/// Keep hardware traversal overrides in the quality state across scalability changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FLumenHardwareRayTracingSettings {
    pub avoid_self_intersections: EAvoidSelfIntersectionsMode,
    pub text_meshes: bool,
    pub static_meshes_wpo: i32,
    pub instances_evaluate_wpo: i32,
    pub nanite_proxies_wpo: bool,
    pub wpo_culling: bool,
    wpo_culling_radius: u32,
    pub max_iterations: u32,
    pub mesh_section_visibility_test: bool,
    pub force_two_sided_shadows: bool,
    shadow_ray_bias: u32,
    shadow_end_bias: u32,
    skip_back_face: u32,
    skip_two_sided: u32,
    min_sample_distance: u32,
    surface_cache_depth_bias: u32,
    screen_probe_bias: u32,
    screen_probe_normal_bias: u32,
    pullback: u32,
}

impl Default for FLumenHardwareRayTracingSettings {
    /// Use the registered hardware ray tracing defaults before applying project layers.
    fn default() -> Self {
        Self {
            avoid_self_intersections: Default::default(),
            text_meshes: true,
            static_meshes_wpo: 1,
            instances_evaluate_wpo: 0,
            nanite_proxies_wpo: true,
            wpo_culling: true,
            wpo_culling_radius: 12000f32.to_bits(),
            max_iterations: 8192,
            mesh_section_visibility_test: true,
            force_two_sided_shadows: false,
            shadow_ray_bias: 1f32.to_bits(),
            shadow_end_bias: 1f32.to_bits(),
            skip_back_face: 5f32.to_bits(),
            skip_two_sided: 1f32.to_bits(),
            min_sample_distance: 10f32.to_bits(),
            surface_cache_depth_bias: 10f32.to_bits(),
            screen_probe_bias: 0.1f32.to_bits(),
            screen_probe_normal_bias: 0.1f32.to_bits(),
            pullback: 8f32.to_bits(),
        }
    }
}

impl FLumenHardwareRayTracingSettings {
    /// Recover the ray tracing evaluation distance in world units.
    pub fn wpo_culling_radius(self) -> f32 {
        f32::from_bits(self.wpo_culling_radius)
    }

    /// Keep the receiver offset nonnegative without clamping the light-end adjustment.
    pub fn direct_shadow_bias(self) -> [f32; 2] {
        [
            f32::from_bits(self.shadow_ray_bias).max(0.),
            f32::from_bits(self.shadow_end_bias),
        ]
    }

    /// Return the geometric skip thresholds without conflating them with the sampling cutoff.
    pub fn skip_distances(self) -> [f32; 2] {
        [self.skip_back_face, self.skip_two_sided].map(f32::from_bits)
    }

    /// Limit surface projection independently from the receiver self-hit rejection distance.
    pub fn surface_cache_depth_bias(self) -> f32 {
        f32::from_bits(self.surface_cache_depth_bias)
    }

    /// Return the minimum distance at which a hit can sample its surface cache.
    pub fn min_sample_distance(self) -> f32 {
        f32::from_bits(self.min_sample_distance)
    }

    /// Return the minimum T, normal offset and continuation pullback for screen probes.
    pub fn screen_probe_bias(self) -> [f32; 3] {
        [
            self.screen_probe_bias,
            self.screen_probe_normal_bias,
            self.pullback,
        ]
        .map(f32::from_bits)
    }

    /// Resolve signed integer controls before selecting the platform permutation.
    fn integer(
        config: &FConfigFile,
        section: &str,
        name: &str,
        previous: i32,
    ) -> Result<i32, String> {
        let key = if name.starts_with("r.") {
            name.to_owned()
        } else {
            format!("r.Lumen.HardwareRayTracing.{name}")
        };
        let values = config.values(section, &key);
        let Some(value) = values.last() else {
            return Ok(previous);
        };
        value
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .parse()
            .map_err(|e| format!("Read [{section}] {key}={value}: {e}"))
    }

    /// Apply independent receiver and screen-probe overrides using the same layered config.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let mode = Self::integer(
            config,
            section,
            "AvoidSelfIntersections",
            self.avoid_self_intersections as i32,
        )
        .map_err(|e| format!("Select Lumen self intersection mode: {e}"))?;
        let iterations =
            Self::integer(config, section, "MaxIterations", self.max_iterations as i32)
                .map_err(|e| format!("Read Lumen ray traversal budget: {e}"))?;
        let scalar = |suffix: &str, previous: u32| {
            let key = format!("r.Lumen.{suffix}");
            FQualityLevels::scalar(config, section, &key, previous)
                .map_err(|e| format!("Resolve {key}: {e}"))
        };
        Ok(Self {
            avoid_self_intersections: match mode {
                ..=0 => EAvoidSelfIntersectionsMode::Disabled,
                1 => EAvoidSelfIntersectionsMode::Retrace,
                3 => EAvoidSelfIntersectionsMode::Automatic,
                _ => EAvoidSelfIntersectionsMode::AnyHit,
            },
            max_iterations: iterations.max(1) as u32,
            text_meshes: Self::integer(
                config,
                section,
                "r.RayTracing.Geometry.Text",
                i32::from(self.text_meshes),
            )
            .map_err(|e| format!("Read text ray tracing policy: {e}"))?
                != 0,
            static_meshes_wpo: Self::integer(
                config,
                section,
                "r.RayTracing.Geometry.StaticMeshes.WPO",
                self.static_meshes_wpo,
            )
            .map_err(|e| format!("Read static geometry WPO policy: {e}"))?,
            instances_evaluate_wpo: Self::integer(
                config,
                section,
                "r.RayTracing.Geometry.InstancedStaticMeshes.EvaluateWPO",
                self.instances_evaluate_wpo,
            )
            .map_err(|e| format!("Read instance WPO policy: {e}"))?,
            nanite_proxies_wpo: Self::integer(
                config,
                section,
                "r.RayTracing.Geometry.NaniteProxies.WPO",
                i32::from(self.nanite_proxies_wpo),
            )
            .map_err(|e| format!("Read proxy WPO policy: {e}"))?
                != 0,
            wpo_culling: Self::integer(
                config,
                section,
                "r.RayTracing.Geometry.StaticMeshes.WPO.Culling",
                i32::from(self.wpo_culling),
            )
            .map_err(|e| format!("Read WPO distance culling: {e}"))?
                > 0,
            wpo_culling_radius: FQualityLevels::scalar(
                config,
                section,
                "r.RayTracing.Geometry.StaticMeshes.WPO.CullingRadius",
                self.wpo_culling_radius,
            )
            .map_err(|e| format!("Read WPO evaluation radius: {e}"))?,
            mesh_section_visibility_test: FQualityLevels::number(
                config,
                section,
                "r.Lumen.HardwareRayTracing.MeshSectionVisibilityTest",
                u32::from(self.mesh_section_visibility_test),
            )
            .map_err(|e| format!("Read material section visibility: {e}"))?
                != 0,
            force_two_sided_shadows: FQualityLevels::number(
                config,
                section,
                "r.LumenScene.DirectLighting.HardwareRayTracing.ForceTwoSided",
                u32::from(self.force_two_sided_shadows),
            )
            .map_err(|e| format!("Read card shadow sidedness: {e}"))?
                != 0,
            shadow_ray_bias: FQualityLevels::scalar(
                config,
                section,
                "r.LumenScene.DirectLighting.HardwareRayTracing.ShadowRayBias",
                self.shadow_ray_bias,
            )
            .map_err(|e| format!("Read card receiver bias: {e}"))?,
            shadow_end_bias: FQualityLevels::scalar(
                config,
                section,
                "r.LumenScene.DirectLighting.HardwareRayTracing.EndBias",
                self.shadow_end_bias,
            )
            .map_err(|e| format!("Read card light endpoint bias: {e}"))?,
            skip_back_face: scalar(
                "HardwareRayTracing.SkipBackFaceHitDistance",
                self.skip_back_face,
            )?,
            skip_two_sided: scalar(
                "HardwareRayTracing.SkipTwoSidedHitDistance",
                self.skip_two_sided,
            )?,
            min_sample_distance: scalar(
                "HardwareRayTracing.MinTraceDistanceToSampleSurfaceCache",
                self.min_sample_distance,
            )?,
            surface_cache_depth_bias: scalar(
                "HardwareRayTracing.SurfaceCacheSampling.DepthBias",
                self.surface_cache_depth_bias,
            )?,
            screen_probe_bias: scalar(
                "ScreenProbeGather.HardwareRayTracing.Bias",
                self.screen_probe_bias,
            )?,
            screen_probe_normal_bias: scalar(
                "ScreenProbeGather.HardwareRayTracing.NormalBias",
                self.screen_probe_normal_bias,
            )?,
            pullback: scalar("HardwareRayTracing.PullbackBias", self.pullback)?,
        })
    }
}

/// Lighting budgets and transport settings read at card update time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FLumenSceneLightingSettings {
    pub direct_update_factor: u32,
    pub indirect_update_factor: u32,
    pub force_full_update: bool,
    pub feedback: bool,
    pub radiosity: bool,
    pub probe_spacing: u32,
    pub hemisphere_resolution: u32,
    pub temporal: bool,
    pub max_frames_accumulated: u32,
    pub fixed_jitter_index: i32,
    pub spatial_filter: bool,
    pub kernel_size: u32,
    pub plane_weighting: bool,
    pub probe_occlusion: bool,
    probe_occlusion_strength: u32,
    frustum_distance: u32,
    max_ray_intensity: u32,
    ray_bias: u32,
    normal_bias: u32,
    plane_depth_scale: u32,
}

impl Default for FLumenSceneLightingSettings {
    /// Start from the renderer defaults before scalability and project overrides.
    fn default() -> Self {
        Self {
            direct_update_factor: 32,
            indirect_update_factor: 64,
            force_full_update: false,
            feedback: true,
            radiosity: true,
            probe_spacing: 4,
            hemisphere_resolution: 4,
            temporal: true,
            max_frames_accumulated: 4,
            fixed_jitter_index: -1,
            spatial_filter: true,
            kernel_size: 1,
            plane_weighting: true,
            probe_occlusion: false,
            probe_occlusion_strength: 0.5f32.to_bits(),
            frustum_distance: 500f32.to_bits(),
            max_ray_intensity: 40f32.to_bits(),
            ray_bias: 0.1f32.to_bits(),
            normal_bias: 0.1f32.to_bits(),
            plane_depth_scale: (-100f32).to_bits(),
        }
    }
}

impl FLumenSceneLightingSettings {
    /// Return the page priority margin with negative values disabling the frustum test.
    pub fn frustum_distance(self) -> f32 {
        f32::from_bits(self.frustum_distance)
    }

    /// Bound the radiance of a single ray in pre-exposed units.
    pub fn max_ray_intensity(self) -> f32 {
        f32::from_bits(self.max_ray_intensity).clamp(0., 1000000.)
    }

    /// Return the near distance and normal displacement for hardware radiosity.
    pub fn trace_bias(self) -> [f32; 2] {
        [self.ray_bias, self.normal_bias].map(f32::from_bits)
    }

    /// Return zero for the permutation that does not allocate hit-distance storage.
    pub fn probe_occlusion_strength(self) -> f32 {
        if self.probe_occlusion {
            f32::from_bits(self.probe_occlusion_strength).clamp(0., 1.)
        } else {
            0.
        }
    }

    /// A zero exponent admits every plane when rejection is disabled.
    pub fn plane_depth_scale(self) -> f32 {
        if self.plane_weighting {
            f32::from_bits(self.plane_depth_scale)
        } else {
            0.
        }
    }

    /// Resolve the spatial pass permutation before allocating its output.
    pub fn filter_kernel(self) -> u32 {
        if self.spatial_filter {
            self.kernel_size.min(2)
        } else {
            0
        }
    }

    /// Resolve the signed temporal override independently from unsigned quality counts.
    fn jitter_index(self, config: &FConfigFile, section: &str) -> Result<i32, String> {
        let key = "r.LumenScene.Radiosity.Temporal.FixedJitterIndex";
        let values = config.values(section, key);
        let Some(value) = values.last() else {
            return Ok(self.fixed_jitter_index);
        };
        value
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .parse::<i32>()
            .map_err(|e| format!("Read [{section}] {key}={value}: {e}"))
    }

    /// Merge lighting variables without dropping inherited quality values.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let count = |name: &str, previous: u32| {
            let key = format!("r.LumenScene.{name}");
            FQualityLevels::number(config, section, &key, previous)
                .map_err(|e| format!("Load {key}: {e}"))
        };
        let flag = |name: &str, value: bool| count(name, u32::from(value)).map(|v| v != 0);
        let scalar = |name: &str, previous: u32| {
            let key = format!("r.LumenScene.{name}");
            FQualityLevels::scalar(config, section, &key, previous)
                .map_err(|e| format!("Load {key}: {e}"))
        };
        let settings = Self {
            direct_update_factor: count("DirectLighting.UpdateFactor", self.direct_update_factor)?,
            indirect_update_factor: count("Radiosity.UpdateFactor", self.indirect_update_factor)?,
            force_full_update: flag("Lighting.ForceLightingUpdate", self.force_full_update)?,
            feedback: flag("Lighting.Feedback", self.feedback)?,
            frustum_distance: scalar(
                "Lighting.MaxDistanceFromFrustumToPrioritize",
                self.frustum_distance,
            )?,
            radiosity: flag("Radiosity", self.radiosity)?,
            probe_spacing: count("Radiosity.ProbeSpacing", self.probe_spacing)?,
            hemisphere_resolution: count(
                "Radiosity.HemisphereProbeResolution",
                self.hemisphere_resolution,
            )?,
            temporal: flag("Radiosity.Temporal", self.temporal)?,
            max_frames_accumulated: count(
                "Radiosity.Temporal.MaxFramesAccumulated",
                self.max_frames_accumulated,
            )?,
            fixed_jitter_index: self
                .jitter_index(config, section)
                .map_err(|e| format!("Resolve radiosity jitter: {e}"))?,
            spatial_filter: flag("Radiosity.SpatialFilterProbes", self.spatial_filter)?,
            kernel_size: count("Radiosity.SpatialFilterProbes.KernelSize", self.kernel_size)?,
            plane_weighting: flag("Radiosity.ProbePlaneWeighting", self.plane_weighting)?,
            probe_occlusion: flag("Radiosity.ProbeOcclusion", self.probe_occlusion)?,
            probe_occlusion_strength: scalar(
                "Radiosity.ProbeOcclusionStrength",
                self.probe_occlusion_strength,
            )?,
            plane_depth_scale: scalar(
                "Radiosity.SpatialFilterProbes.PlaneWeightingDepthScale",
                self.plane_depth_scale,
            )?,
            max_ray_intensity: scalar("Radiosity.MaxRayIntensity", self.max_ray_intensity)?,
            ray_bias: scalar("Radiosity.HardwareRayTracing.Bias", self.ray_bias)?,
            normal_bias: scalar("Radiosity.HardwareRayTracing.NormalBias", self.normal_bias)?,
        };
        if settings.temporal && settings.max_frames_accumulated == 0 {
            return Err(format!("Invalid radiosity jitter period in [{section}]"));
        }
        Ok(settings)
    }
}

/// Group feedback sampling and compaction controls in their original configuration domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FLumenSurfaceCacheFeedbackSettings {
    pub enabled: bool,
    tile_size: u32,
    unique_elements: u32,
    res_level_bias: u32,
    min_page_hits: u32,
}

impl Default for FLumenSurfaceCacheFeedbackSettings {
    /// Use the native feedback lattice and page admission threshold.
    fn default() -> Self {
        Self {
            enabled: true,
            tile_size: 16,
            unique_elements: 1024,
            res_level_bias: (-0.5f32).to_bits(),
            min_page_hits: 16f32.to_bits(),
        }
    }
}

impl FLumenSurfaceCacheFeedbackSettings {
    /// Return the power-of-two period used by both Morton jitter and page retention.
    pub fn tile_size(self) -> u32 {
        self.tile_size.clamp(1, 256).next_power_of_two()
    }

    /// Size the compacted buffer including its first counter record.
    pub fn unique_elements(self) -> u32 {
        self.unique_elements.clamp(1, 16 * 1024).next_power_of_two()
    }

    /// Expose the signed mip offset used by the surface sampling shader.
    pub fn res_level_bias(self) -> f32 {
        f32::from_bits(self.res_level_bias)
    }

    /// Preserve fractional thresholds when testing the packed page count.
    pub fn min_page_hits(self) -> f32 {
        f32::from_bits(self.min_page_hits)
    }

    /// Read signed settings before clamping negative capacities to their minimum.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let count = |name: &str, fallback: u32| -> Result<u32, String> {
            let key = format!("r.LumenScene.SurfaceCache.Feedback.{name}");
            let values = config.values(section, &key);
            let Some(raw) = values.last() else {
                return Ok(fallback);
            };
            let value = raw
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<i32>()
                .map_err(|e| format!("Read [{section}] {key}={raw}: {e}"))?;
            Ok(value.max(0) as u32)
        };
        let scalar = |name: &str, value: u32| {
            let key = format!("r.LumenScene.SurfaceCache.Feedback.{name}");
            FQualityLevels::scalar(config, section, &key, value)
                .map_err(|e| format!("Read feedback control {key}: {e}"))
        };
        Ok(Self {
            enabled: FQualityLevels::number(
                config,
                section,
                "r.LumenScene.SurfaceCache.Feedback",
                u32::from(self.enabled),
            )
            .map_err(|e| format!("Read surface cache feedback switch: {e}"))?
                != 0,
            tile_size: count("TileSize", self.tile_size)?,
            unique_elements: count("UniqueElements", self.unique_elements)?,
            res_level_bias: scalar("ResLevelBias", self.res_level_bias)?,
            min_page_hits: scalar("MinPageHits", self.min_page_hits)?,
        })
    }
}

/// Preserve floating-point scalability values as bits for exact view history comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FSurfaceCacheSettings {
    pub feedback: FLumenSurfaceCacheFeedbackSettings,
    pub keep_unused_pages: u32,
    pub capture_invalidation: bool,
    fixed_debug_resolution: u32,
    pub scene_view: FLumenSceneViewSettings,
    pub lighting: FLumenSceneLightingSettings,
    pub compress: u32,
    pub atlas_size: u32,
    pub captures_per_frame: u32,
    pub removes_per_frame: u32,
    pub capture_factor: u32,
    pub card_min_resolution: u32,
    pub card_max_resolution: u32,
    pub ortho_min_resolution: u32,
    pub fast_camera: bool,
    pub allow_card_sharing: bool,
    pub allow_downsample_from_self: bool,
    pub recapture_every_frame: bool,
    pub freeze: bool,
    pub freeze_update_frame: bool,
    capture_refresh_fraction: u32,
    texel_density_scale: u32,
    max_texel_density: u32,
    clip_sphere_radius: u32,
    guard_band_fraction: u32,
    capture_margin: u32,
}

impl Default for FSurfaceCacheSettings {
    /// Start from the registered values before loading scalability and project overrides.
    fn default() -> Self {
        Self {
            scene_view: FLumenSceneViewSettings::default(),
            feedback: Default::default(),
            keep_unused_pages: 256,
            capture_invalidation: true,
            fixed_debug_resolution: (-1f32).to_bits(),
            lighting: FLumenSceneLightingSettings::default(),
            compress: 1,
            atlas_size: 4096,
            captures_per_frame: 300,
            removes_per_frame: 512,
            capture_factor: 64,
            card_min_resolution: 4,
            card_max_resolution: 512,
            ortho_min_resolution: 1,
            fast_camera: false,
            allow_card_sharing: true,
            allow_downsample_from_self: true,
            recapture_every_frame: false,
            freeze: false,
            freeze_update_frame: false,
            capture_refresh_fraction: 0.125f32.to_bits(),
            texel_density_scale: 100f32.to_bits(),
            max_texel_density: 0.2f32.to_bits(),
            clip_sphere_radius: 0,
            guard_band_fraction: 0.02f32.to_bits(),
            capture_margin: 0,
        }
    }
}

impl FSurfaceCacheSettings {
    /// Apply the optional debug resolution before truncation and snapping.
    pub fn card_resolution(self, projected: f32) -> f32 {
        let fixed = f32::from_bits(self.fixed_debug_resolution);
        if fixed > 0. { fixed } else { projected }
    }

    /// Hold both the frame clock and per-page timestamps under either freeze mode.
    pub fn update_frame_frozen(self) -> bool {
        self.freeze || self.freeze_update_frame
    }

    /// Retain physical pages until their address space or sharing policy changes.
    pub fn retains_pages(self, next: Self) -> bool {
        !next.recapture_every_frame
            && self.compress == next.compress
            && self.feedback.res_level_bias == next.feedback.res_level_bias
            && self.atlas_size == next.atlas_size
            && self.allow_card_sharing == next.allow_card_sharing
            && self.allow_downsample_from_self == next.allow_downsample_from_self
    }

    /// Initialize a capture policy without loading a project or scalability group.
    pub fn for_camera(fast_camera: bool) -> Self {
        Self {
            fast_camera,
            ..Self::default()
        }
    }

    /// Decode the fraction shared by the page and texel refresh budgets.
    pub fn capture_refresh_fraction(self) -> f32 {
        f32::from_bits(self.capture_refresh_fraction).clamp(0., 1.)
    }

    /// Return the near-field projection factor before applying resolution scaling.
    pub fn texel_density_scale(self) -> f32 {
        f32::from_bits(self.texel_density_scale)
    }

    /// Return the world-space density cap used by both culling policies.
    pub fn max_texel_density(self) -> f32 {
        f32::from_bits(self.max_texel_density)
    }

    /// Return the level-zero radius with nonpositive values disabling quantization.
    pub fn clip_sphere_radius(self) -> f32 {
        f32::from_bits(self.clip_sphere_radius)
    }

    /// Read the clip sphere guard width as a fraction of the diameter.
    pub fn guard_band_fraction(self) -> f32 {
        f32::from_bits(self.guard_band_fraction)
    }

    /// Extend the camera's scene range before culling primitives and cards.
    pub fn capture_margin(self) -> f32 {
        f32::from_bits(self.capture_margin)
    }

    /// Layer surface cache controls without resetting unrelated quality groups.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let count = |name: &str, value: u32| {
            let key = format!("r.LumenScene.SurfaceCache.{name}");
            FQualityLevels::number(config, section, &key, value)
                .map_err(|e| format!("Read {key}: {e}"))
        };
        let scalar = |name: &str, value: u32| {
            let key = format!("r.LumenScene.SurfaceCache.{name}");
            FQualityLevels::scalar(config, section, &key, value)
                .map_err(|e| format!("Read {key}: {e}"))
        };
        let fast_camera = FQualityLevels::number(
            config,
            section,
            "r.LumenScene.FastCameraMode",
            u32::from(self.fast_camera),
        )
        .map_err(|e| format!("Read fast camera mode: {e}"))?
            != 0;
        let ortho_min_resolution = FQualityLevels::number(
            config,
            section,
            "r.Lumen.Ortho.LumenSceneMinCardResolution",
            self.ortho_min_resolution,
        )
        .map_err(|e| format!("Read orthographic card resolution: {e}"))?;
        Ok(Self {
            fast_camera,
            ortho_min_resolution,
            feedback: self
                .feedback
                .layered(config, section)
                .map_err(|e| format!("Resolve surface sampling controls: {e}"))?,
            keep_unused_pages: count("NumFramesToKeepUnusedPages", self.keep_unused_pages)?,
            capture_invalidation: count(
                "CardCaptureEnableInvalidation",
                u32::from(self.capture_invalidation),
            )? != 0,
            fixed_debug_resolution: scalar(
                "CardFixedDebugResolution",
                self.fixed_debug_resolution,
            )?,
            lighting: self
                .lighting
                .layered(config, section)
                .map_err(|e| format!("Resolve surface cache lighting: {e}"))?,
            scene_view: self
                .scene_view
                .layered(config, section)
                .map_err(|e| format!("Load Lumen view settings: {e}"))?,
            compress: count("Compress", self.compress)?,
            atlas_size: count("AtlasSize", self.atlas_size)?,
            captures_per_frame: count("CardCapturesPerFrame", self.captures_per_frame)?,
            removes_per_frame: count("RemovesPerFrame", self.removes_per_frame)?,
            capture_factor: count("CardCaptureFactor", self.capture_factor)?,
            card_min_resolution: count("CardMinResolution", self.card_min_resolution)?,
            card_max_resolution: count("CardMaxResolution", self.card_max_resolution)?,
            allow_card_sharing: count("AllowCardSharing", u32::from(self.allow_card_sharing))? != 0,
            allow_downsample_from_self: count(
                "AllowCardDownsampleFromSelf",
                u32::from(self.allow_downsample_from_self),
            )? != 0,
            recapture_every_frame: count(
                "RecaptureEveryFrame",
                u32::from(self.recapture_every_frame),
            )? != 0,
            freeze: count("Freeze", u32::from(self.freeze))? != 0,
            freeze_update_frame: count("FreezeUpdateFrame", u32::from(self.freeze_update_frame))?
                != 0,
            capture_refresh_fraction: scalar(
                "CardCaptureRefreshFraction",
                self.capture_refresh_fraction,
            )?,
            texel_density_scale: scalar("CardTexelDensityScale", self.texel_density_scale)?,
            max_texel_density: scalar("CardMaxTexelDensity", self.max_texel_density)?,
            clip_sphere_radius: scalar("CardClipSphereCulling.Radius", self.clip_sphere_radius)?,
            guard_band_fraction: scalar(
                "CardClipSphereCulling.GuardBandFraction",
                self.guard_band_fraction,
            )?,
            capture_margin: scalar("CardCaptureMargin", self.capture_margin)?,
        })
    }
}

/// Volumetric fog shares the shadow quality group and accepts per-project overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FVolumetricFogSettings {
    pub shadow_quality: u32,
    pub enabled: bool,
    pub grid_pixel_size: u32,
    pub grid_size_z: u32,
    pub filtering_quality: u32,
    pub temporal_reprojection: bool,
    pub jitter: bool,
    pub history_miss_supersample_count: u32,
    history_weight: u32,
    upsample_jitter_multiplier: u32,
    depth_distribution_scale: u32,
}

impl Default for FVolumetricFogSettings {
    /// Start at Epic quality until a saved scalability group is applied.
    fn default() -> Self {
        Self::for_shadow_quality(3)
    }
}

impl FVolumetricFogSettings {
    /// Apply the shadow group's volumetric grid dimensions from base scalability.
    pub fn for_shadow_quality(level: u32) -> Self {
        let shadow_quality = level.min(4);
        let (grid_pixel_size, grid_size_z) = match shadow_quality {
            4 => (4, 128),
            3 => (8, 128),
            _ => (16, 64),
        };
        Self {
            shadow_quality,
            enabled: shadow_quality >= 2,
            grid_pixel_size,
            grid_size_z,
            filtering_quality: 0,
            temporal_reprojection: true,
            jitter: true,
            history_miss_supersample_count: if shadow_quality == 4 { 16 } else { 4 },
            history_weight: 0.9f32.to_bits(),
            upsample_jitter_multiplier: 0,
            depth_distribution_scale: 32f32.to_bits(),
        }
    }

    /// Read the temporal weight in the pre-exposed scattering domain.
    pub fn history_weight(self) -> f32 {
        f32::from_bits(self.history_weight)
    }

    /// Convert the upsampling jitter fraction to primary pixels.
    pub fn upsample_jitter(self) -> f32 {
        self.grid_pixel_size as f32 * f32::from_bits(self.upsample_jitter_multiplier)
    }

    /// Read slices per depth octave while retaining bitwise quality identity.
    pub fn depth_distribution_scale(self) -> f32 {
        f32::from_bits(self.depth_distribution_scale)
    }

    /// Resolve signed console variables before applying the renderer's bounds.
    fn integer(
        config: &FConfigFile,
        section: &str,
        key: &str,
        previous: u32,
    ) -> Result<i32, String> {
        let values = config.values(section, key);
        let Some(raw) = values.last() else {
            return i32::try_from(previous).map_err(|e| format!("Previous {key}: {e}"));
        };
        let literal = raw.split(';').next().unwrap_or_default().trim();
        match literal.to_ascii_lowercase().as_str() {
            "true" => Ok(1),
            "false" => Ok(0),
            _ => literal
                .parse()
                .map_err(|e| format!("Parse [{section}] {key}={raw}: {e}")),
        }
    }

    /// Layer fog CVars independently from post-processing and GI settings.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let read = |key: &str, value| {
            Self::integer(config, section, key, value)
                .map_err(|e| format!("Read volumetric fog option: {e}"))
        };
        let scale = FQualityLevels::scalar(
            config,
            section,
            "r.VolumetricFog.DepthDistributionScale",
            self.depth_distribution_scale,
        )
        .map_err(|e| format!("Read volume depth spacing: {e}"))?;
        let settings = Self {
            enabled: read("r.VolumetricFog", u32::from(self.enabled))? != 0,
            grid_pixel_size: read("r.VolumetricFog.GridPixelSize", self.grid_pixel_size)?.max(1)
                as u32,
            grid_size_z: read("r.VolumetricFog.GridSizeZ", self.grid_size_z)?.max(1) as u32,
            filtering_quality: read("r.VolumetricFog.Filtering.Quality", self.filtering_quality)?
                .clamp(0, 2) as u32,
            depth_distribution_scale: scale,
            temporal_reprojection: read(
                "r.VolumetricFog.TemporalReprojection",
                u32::from(self.temporal_reprojection),
            )? != 0,
            jitter: read("r.VolumetricFog.Jitter", u32::from(self.jitter))? != 0,
            history_weight: FQualityLevels::scalar(
                config,
                section,
                "r.VolumetricFog.HistoryWeight",
                self.history_weight,
            )
            .map_err(|e| format!("Read scattering history weight: {e}"))?,
            upsample_jitter_multiplier: FQualityLevels::scalar(
                config,
                section,
                "r.VolumetricFog.UpsampleJitterMultiplier",
                self.upsample_jitter_multiplier,
            )
            .map_err(|e| format!("Read scattering upsample jitter: {e}"))?,
            history_miss_supersample_count: match read(
                "r.VolumetricFog.HistoryMissSupersampleCount",
                self.history_miss_supersample_count,
            )? {
                ..=1 => 1,
                2..=4 => 4,
                5..=8 => 8,
                _ => 16,
            },
            ..self
        };
        if settings.depth_distribution_scale() <= 0. {
            return Err(format!("Non-positive depth distribution in [{section}]"));
        }
        Ok(settings)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FLumenTracingSettings {
    prefilter_mip_bias: u32,
    leaking_roughness: u32,
    reflection_average_albedo: u32,
    pub height_fog: bool,
    pub height_fog_on_gi: bool,
}

impl Default for FLumenTracingSettings {
    /// Initialize sky and fog controls before applying scalability and project layers.
    fn default() -> Self {
        Self {
            prefilter_mip_bias: 1f32.to_bits(),
            leaking_roughness: 0.3f32.to_bits(),
            reflection_average_albedo: 0.25f32.to_bits(),
            height_fog: true,
            height_fog_on_gi: false,
        }
    }
}

impl FLumenTracingSettings {
    /// Bind sky reflection controls without discarding the original values between layers.
    pub fn skylight(self) -> [f32; 3] {
        [
            f32::from_bits(self.prefilter_mip_bias).clamp(0., 16.),
            f32::from_bits(self.leaking_roughness),
            f32::from_bits(self.reflection_average_albedo).max(0.),
        ]
    }

    /// Resolve the independent global and diffuse fog switches at sampling time.
    pub fn sample_height_fog_on_gi(self) -> bool {
        self.height_fog && self.height_fog_on_gi
    }

    /// Accumulate view-independent Lumen controls in configuration precedence order.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let scalar = |name: &str, value: u32| {
            FQualityLevels::scalar(config, section, name, value)
                .map_err(|e| format!("Resolve {name}: {e}"))
        };
        let enabled = |name: &str, value: bool| {
            FQualityLevels::number(config, section, name, value.into())
                .map(|v| v > 0)
                .map_err(|e| format!("Resolve {name}: {e}"))
        };
        Ok(Self {
            prefilter_mip_bias: scalar(
                "r.Lumen.SkylightPrefilterMipBias",
                self.prefilter_mip_bias,
            )?,
            leaking_roughness: scalar("r.Lumen.SkylightLeaking.Roughness", self.leaking_roughness)?,
            reflection_average_albedo: scalar(
                "r.Lumen.SkylightLeaking.ReflectionAverageAlbedo",
                self.reflection_average_albedo,
            )?,
            height_fog: enabled("r.Lumen.HeightFog", self.height_fog)?,
            height_fog_on_gi: enabled("r.Lumen.HeightFogOnGI", self.height_fog_on_gi)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FQualityLevels {
    pub volumetric_fog: FVolumetricFogSettings,
    pub surface_cache: FSurfaceCacheSettings,
    pub hardware_ray_tracing: FLumenHardwareRayTracingSettings,
    pub lumen_tracing: FLumenTracingSettings,
    pub keep_cached_probes: u32,
    pub radiance_cache_force_full_update: bool,
    pub temporary_atlas_downsample_factor: u32,
    radiance_cache_downsample_distance: u32,
    force_uniform_trace_tile_level: i32,
    clipmap_world_extent: u32,
    reprojection_radius_scale: u32,
    pub spatial_filter_probes: bool,
    spatial_filter_max_radiance_hit_angle: u32,
    radiance_cache_max_frames_accumulated: u32,
    pub gather: FScreenProbeGatherSettings,
    pub eye_adaptation: FEyeAdaptationSettings,
    pub anti_aliasing_quality: u32,
    pub anti_aliasing_method: u32,
    pub editor_primitive_samples: u32,
    pub fxaa_quality: u32,
    pub upscale_quality: u32,
    pub upscale_softness_bits: u32,
    pub post_process_quality: u32,
    pub bloom_quality: u32,
    pub filter_scale_milli: u32,
    pub global_illumination_quality: u32,
    pub diffuse_indirect: bool,
    pub stochastic_interpolation: bool,
    pub history_fix: bool,
    pub trace_budget: u32,
    pub octahedron_resolution: u32,
    pub downsample_factor: u32,
}

impl Default for FQualityLevels {
    /// Use the Epic preset before any device or project overrides are available.
    fn default() -> Self {
        Self {
            volumetric_fog: Default::default(),
            surface_cache: FSurfaceCacheSettings::default(),
            hardware_ray_tracing: Default::default(),
            lumen_tracing: Default::default(),
            keep_cached_probes: 8,
            radiance_cache_force_full_update: false,
            temporary_atlas_downsample_factor: 6,
            radiance_cache_downsample_distance: 4000f32.to_bits(),
            force_uniform_trace_tile_level: -1,
            clipmap_world_extent: 2500f32.to_bits(),
            reprojection_radius_scale: 1.5f32.to_bits(),
            spatial_filter_probes: true,
            spatial_filter_max_radiance_hit_angle: 0.2f32.to_bits(),
            radiance_cache_max_frames_accumulated: 4f32.to_bits(),
            gather: FScreenProbeGatherSettings::default(),
            eye_adaptation: FEyeAdaptationSettings::default(),
            anti_aliasing_quality: 3,
            anti_aliasing_method: 4,
            editor_primitive_samples: 4,
            fxaa_quality: 4,
            upscale_quality: 3,
            upscale_softness_bits: 1f32.to_bits(),
            post_process_quality: 3,
            bloom_quality: 5,
            filter_scale_milli: 1000,
            global_illumination_quality: 3,
            diffuse_indirect: true,
            stochastic_interpolation: false,
            history_fix: true,
            trace_budget: 150,
            octahedron_resolution: 8,
            downsample_factor: 16,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FScreenProbeTraceSettings {
    pub enabled: bool,
    pub full_resolution: bool,
    pub skip_foliage: bool,
    pub skip_hair: bool,
    pub skip_unlit: bool,
    pub iterations: u32,
    pub certainty_steps: u32,
    pub minimum_occupancy: u32,
    pub thickness: f32,
    pub history_thickness: f32,
    pub hair_bias: f32,
    pub relative_speed: f32,
}

/// Store the exact finite scalar values so a configuration change invalidates view histories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FScreenProbeGatherSettings {
    screen_traces: bool,
    trace_full_resolution: bool,
    skip_foliage: bool,
    skip_hair: bool,
    skip_unlit: bool,
    trace_iterations: u32,
    trace_thickness: u32,
    trace_history_thickness: u32,
    trace_certainty_steps: u32,
    trace_minimum_occupancy: u32,
    trace_hair_bias: u32,
    trace_relative_speed: u32,
    slices: u32,
    steps: u32,
    reject_fraction: u32,
    reject_power: u32,
    max_albedo: u32,
    foliage_strength: u32,
    rough_specular: u32,
    foliage_rough_specular: u32,
    apply_material_ao: bool,
    short_range_ao: bool,
    ao_temporal: bool,
    ao_clamp: u32,
    fast_clamp: bool,
    distance: u32,
    foliage_distance: u32,
    reject_normal: bool,
    normal_angle: u32,
    moving_fraction: u32,
    max_fast: u32,
    frames: u32,
    fix_frames: u32,
    fix_samples: u32,
    fix_radius: u32,
    fix_depth: u32,
    spatial_disocclusion_frames: u32,
    spatial_disocclusion_fraction: u32,
    spatial_position_weight: u32,
    spatial_hit_angle: u32,
    ray_intensity: u32,
}

impl Default for FScreenProbeGatherSettings {
    /// Initialize the screen probe CVars before scalability layers are resolved.
    fn default() -> Self {
        Self {
            slices: 2,
            screen_traces: true,
            trace_full_resolution: true,
            skip_foliage: true,
            skip_hair: false,
            skip_unlit: false,
            trace_iterations: 50,
            trace_thickness: 0.02f32.to_bits(),
            trace_history_thickness: 0.005f32.to_bits(),
            trace_certainty_steps: 4,
            trace_minimum_occupancy: 0,
            trace_hair_bias: 2f32.to_bits(),
            trace_relative_speed: 0.005f32.to_bits(),
            steps: 3,
            reject_fraction: 0.3_f32.to_bits(),
            reject_power: 1_f32.to_bits(),
            max_albedo: 0.5_f32.to_bits(),
            foliage_strength: 0.7_f32.to_bits(),
            rough_specular: 0.8_f32.to_bits(),
            foliage_rough_specular: 0.8_f32.to_bits(),
            apply_material_ao: true,
            short_range_ao: true,
            ao_temporal: true,
            ao_clamp: 1_f32.to_bits(),
            fast_clamp: false,
            distance: 0.01_f32.to_bits(),
            foliage_distance: 0.03_f32.to_bits(),
            reject_normal: false,
            normal_angle: 45_f32.to_bits(),
            moving_fraction: 0.1_f32.to_bits(),
            max_fast: 0.9_f32.to_bits(),
            frames: 10_f32.to_bits(),
            fix_frames: 4_f32.to_bits(),
            fix_samples: 8,
            fix_radius: 16_f32.to_bits(),
            fix_depth: 10000_f32.to_bits(),
            spatial_disocclusion_frames: 4,
            spatial_disocclusion_fraction: 0.4_f32.to_bits(),
            spatial_position_weight: 1000_f32.to_bits(),
            spatial_hit_angle: 10_f32.to_bits(),
            ray_intensity: 10_f32.to_bits(),
        }
    }
}

impl FScreenProbeGatherSettings {
    /// Resolve quality and renderer overrides while retaining values from the preceding layer.
    fn layered(self, config: &FConfigFile, section: &str) -> Result<Self, String> {
        let integer = |name: &str, value| {
            let key = format!("r.Lumen.ScreenProbeGather.{name}");
            FQualityLevels::number(config, section, &key, value)
                .map_err(|e| format!("Resolve {key}: {e}"))
        };
        let scalar = |name: &str, value| {
            let key = format!("r.Lumen.ScreenProbeGather.{name}");
            FQualityLevels::scalar(config, section, &key, value)
                .map_err(|e| format!("Resolve {key}: {e}"))
        };
        let settings = Self {
            slices: integer("ShortRangeAO.HorizonSearch.SliceCount", self.slices)?,
            steps: integer("ShortRangeAO.HorizonSearch.StepsPerSlice", self.steps)?,
            reject_fraction: scalar(
                "ShortRangeAO.HorizonSearch.ForegroundSampleRejectDistanceFraction",
                self.reject_fraction,
            )?,
            reject_power: scalar(
                "ShortRangeAO.HorizonSearch.ForegroundSampleRejectPower",
                self.reject_power,
            )?,
            max_albedo: scalar("ShortRangeAO.MaxMultibounceAlbedo", self.max_albedo)?,
            rough_specular: scalar("MaxRoughnessToEvaluateRoughSpecular", self.rough_specular)?,
            foliage_rough_specular: scalar(
                "MaxRoughnessToEvaluateRoughSpecularForFoliage",
                self.foliage_rough_specular,
            )?,
            foliage_strength: scalar(
                "ShortRangeAO.FoliageOcclusionStrength",
                self.foliage_strength,
            )?,
            apply_material_ao: integer("MaterialAO", u32::from(self.apply_material_ao))? != 0,
            short_range_ao: integer("ShortRangeAO", u32::from(self.short_range_ao))? != 0,
            ao_temporal: integer("ShortRangeAO.Temporal", u32::from(self.ao_temporal))? != 0,
            ao_clamp: scalar(
                "ShortRangeAO.Temporal.NeighborhoodClampScale",
                self.ao_clamp,
            )?,
            distance: scalar("Temporal.DistanceThreshold", self.distance)?,
            foliage_distance: scalar(
                "Temporal.DistanceThresholdForFoliage",
                self.foliage_distance,
            )?,
            reject_normal: integer(
                "Temporal.RejectBasedOnNormal",
                u32::from(self.reject_normal),
            )? != 0,
            normal_angle: scalar("Temporal.NormalThreshold", self.normal_angle)?,
            fast_clamp: integer(
                "Temporal.FastUpdateModeUseNeighborhoodClamp",
                u32::from(self.fast_clamp),
            )? != 0,
            moving_fraction: scalar(
                "Temporal.FractionOfLightingMovingForFastUpdateMode",
                self.moving_fraction,
            )?,
            max_fast: scalar("Temporal.MaxFastUpdateModeAmount", self.max_fast)?,
            frames: scalar("Temporal.MaxFramesAccumulated", self.frames)?,
            fix_frames: scalar("HistoryFix.NumFrames", self.fix_frames)?,
            fix_samples: integer("HistoryFix.NumSamples", self.fix_samples)?,
            fix_radius: scalar("HistoryFix.KernelRadius", self.fix_radius)?,
            fix_depth: scalar("HistoryFix.DepthWeightScale", self.fix_depth)?,
            spatial_disocclusion_frames: integer(
                "SpatialFilter.DisocclusionMaxFrames",
                self.spatial_disocclusion_frames,
            )?,
            spatial_disocclusion_fraction: scalar(
                "SpatialFilter.DisocclusionFraction",
                self.spatial_disocclusion_fraction,
            )?,
            spatial_position_weight: scalar(
                "SpatialFilterPositionWeightScale",
                self.spatial_position_weight,
            )?,
            spatial_hit_angle: scalar("SpatialFilterMaxRadianceHitAngle", self.spatial_hit_angle)?,
            ray_intensity: scalar("MaxRayIntensity", self.ray_intensity)?,
            screen_traces: integer("ScreenTraces", u32::from(self.screen_traces))? != 0,
            trace_full_resolution: integer(
                "ScreenTraces.HZBTraversal.FullResDepth",
                u32::from(self.trace_full_resolution),
            )? != 0,
            skip_foliage: integer(
                "ScreenTraces.HZBTraversal.SkipFoliageHits",
                u32::from(self.skip_foliage),
            )? != 0,
            skip_hair: integer(
                "ScreenTraces.HZBTraversal.SkipHairHits",
                u32::from(self.skip_hair),
            )? != 0,
            skip_unlit: integer(
                "ScreenTraces.HZBTraversal.SkipUnlitHits",
                u32::from(self.skip_unlit),
            )? != 0,
            trace_iterations: integer(
                "ScreenTraces.HZBTraversal.MaxIterations",
                self.trace_iterations,
            )?,
            trace_thickness: scalar(
                "ScreenTraces.HZBTraversal.RelativeDepthThickness",
                self.trace_thickness,
            )?,
            trace_history_thickness: scalar(
                "ScreenTraces.HZBTraversal.HistoryDepthTestRelativeThickness",
                self.trace_history_thickness,
            )?,
            trace_certainty_steps: integer(
                "ScreenTraces.HZBTraversal.NumThicknessStepsToDetermineCertainty",
                self.trace_certainty_steps,
            )?,
            trace_minimum_occupancy: integer(
                "ScreenTraces.MinimumOccupancy",
                self.trace_minimum_occupancy,
            )?,
            trace_hair_bias: scalar("ScreenTraces.HairBias", self.trace_hair_bias)?,
            trace_relative_speed: scalar(
                "Temporal.RelativeSpeedDifferenceToConsiderLightingMoving",
                self.trace_relative_speed,
            )?,
        };
        if settings.trace_iterations > 4095
            || settings.trace_certainty_steps > 255
            || settings.trace_minimum_occupancy > 127
        {
            return Err(format!(
                "Screen probe traversal limits exceed shader parameter capacity in [{section}]"
            ));
        }
        if settings.slices == 0
            || settings.steps == 0
            || f32::from_bits(settings.reject_fraction) <= 0.
        {
            return Err(format!("Invalid horizon search geometry in [{section}]"));
        }
        if f32::from_bits(settings.ray_intensity) <= 0. {
            return Err(format!(
                "Expected a positive probe ray intensity in [{section}]"
            ));
        }
        Ok(settings)
    }

    /// Resolve trace permutations independently from the availability of previous scene color.
    pub fn screen_tracing(self, enabled: bool) -> FScreenProbeTraceSettings {
        FScreenProbeTraceSettings {
            enabled: self.screen_traces && enabled,
            full_resolution: self.trace_full_resolution,
            skip_foliage: self.skip_foliage,
            skip_hair: self.skip_hair,
            skip_unlit: self.skip_unlit,
            iterations: self.trace_iterations,
            certainty_steps: if self.skip_foliage {
                0
            } else {
                self.trace_certainty_steps
            },
            minimum_occupancy: self.trace_minimum_occupancy,
            thickness: f32::from_bits(self.trace_thickness),
            history_thickness: f32::from_bits(self.trace_history_thickness),
            hair_bias: f32::from_bits(self.trace_hair_bias),
            relative_speed: f32::from_bits(self.trace_relative_speed),
        }
    }

    /// Resolve trace composition and the three neighborhood passes in shader order.
    pub fn spatial_filter(self) -> [f32; 6] {
        let angle = f32::from_bits(self.spatial_hit_angle).to_radians();
        [
            self.spatial_disocclusion_frames as f32,
            f32::from_bits(self.spatial_disocclusion_fraction),
            f32::from_bits(self.spatial_position_weight),
            angle.clamp(0., std::f32::consts::PI),
            f32::from_bits(self.ray_intensity).min(100000.),
            self.normal_threshold().unwrap_or(-2.),
        ]
    }

    /// Select the history window using the final gather lighting update speed.
    pub fn history_frames(self, speed: f32) -> u32 {
        let scale = speed.clamp(0.5, 8.).sqrt().recip();
        (f32::from_bits(self.frames) * scale)
            .round()
            .clamp(1., 255.) as u32
    }

    /// Return the sampling counts and foreground distance response for the horizon pass.
    pub fn horizon(self) -> [f32; 4] {
        [
            self.slices as f32,
            self.steps as f32,
            f32::from_bits(self.reject_fraction),
            f32::from_bits(self.reject_power).clamp(0.1, 10.),
        ]
    }

    /// Bind the trace cutoff and both material classes of probe integration thresholds.
    pub fn rough_specular(self, foliage_trace: f32) -> [u32; 3] {
        [
            foliage_trace.to_bits(),
            self.rough_specular,
            self.foliage_rough_specular,
        ]
    }

    /// Resolve separate integration and composite controls for the active post-process volume.
    pub fn occlusion(self, intensity: f32) -> [f32; 4] {
        [
            self.max_albedo(),
            f32::from(self.apply_material_ao),
            if self.short_range_ao {
                intensity.clamp(0., 1.)
            } else {
                0.
            },
            f32::from_bits(self.foliage_strength).clamp(0., 1.),
        ]
    }

    /// Select the material reflectance bound for indirect multibounce.
    pub fn max_albedo(self) -> f32 {
        f32::from_bits(self.max_albedo).clamp(0., 1.)
    }

    /// Resolve motion sensitivity and the per-component AO standard deviation multiplier.
    pub fn temporal(self) -> [f32; 3] {
        [
            f32::from_bits(self.moving_fraction).max(0.001).recip(),
            f32::from_bits(self.max_fast).clamp(0., 1.),
            f32::from_bits(self.ao_clamp).max(0.),
        ]
    }

    /// Keep temporal lighting and short range accumulation independently selectable.
    pub fn temporal_ao(self) -> bool {
        self.ao_temporal
    }

    /// Request a radiance neighborhood only for the fast update permutation.
    pub fn fast_clamp(self) -> bool {
        self.fast_clamp
    }

    /// Select separate relative depth tolerances for ordinary surfaces and backlit leaves.
    pub fn distance_thresholds(self) -> [f32; 2] {
        [self.distance, self.foliage_distance].map(|bits| f32::from_bits(bits).max(0.))
    }

    /// Convert the configured angular rejection threshold once per view.
    pub fn normal_threshold(self) -> Option<f32> {
        self.reject_normal
            .then(|| f32::from_bits(self.normal_angle).to_radians().cos())
    }

    /// Disable repair when the sample count or the fade duration is zero.
    pub fn history_fix(self, frames: u32) -> Option<[f32; 4]> {
        let duration = f32::from_bits(self.fix_frames).min(frames as f32);
        if duration <= 0. || self.fix_samples == 0 {
            return None;
        }
        Some([
            duration,
            self.fix_samples.min(32).div_ceil(2) as f32,
            f32::from_bits(self.fix_radius).clamp(1., 64.),
            f32::from_bits(self.fix_depth).max(0.),
        ])
    }
}

impl FQualityLevels {
    /// Return the radius of the innermost radiance lattice in world units.
    pub fn clipmap_world_extent(self) -> f32 {
        f32::from_bits(self.clipmap_world_extent)
    }

    /// Return the parallax sphere radius relative to the minimum probe trace distance.
    pub fn reprojection_radius_scale(self) -> f32 {
        f32::from_bits(self.reprojection_radius_scale)
    }

    /// Decode the world-space distance used to classify probe trace cost.
    pub fn radiance_cache_downsample_distance(self) -> f32 {
        f32::from_bits(self.radiance_cache_downsample_distance)
    }

    /// Select the uniform trace resolution for non-adaptive cache updates.
    pub fn uniform_trace_tile_level(self) -> u32 {
        u32::from(self.force_uniform_trace_tile_level != 0)
    }

    /// Return the angular width used for neighboring radiance hits.
    pub fn spatial_filter_max_radiance_hit_angle(self) -> f32 {
        f32::from_bits(self.spatial_filter_max_radiance_hit_angle)
    }

    /// Compute the contribution of a new sample when an existing trace is refreshed.
    pub fn radiance_cache_new_data_weight(self) -> f32 {
        f32::from_bits(self.radiance_cache_max_frames_accumulated)
            .max(1.)
            .recip()
    }

    /// Preserve finite CVar values exactly in the comparable quality state.
    fn scalar(
        config: &FConfigFile,
        section: &str,
        key: &str,
        previous: u32,
    ) -> Result<u32, String> {
        let values = config.values(section, key);
        let Some(raw) = values.last() else {
            return Ok(previous);
        };
        let literal = raw.split(';').next().unwrap_or_default().trim();
        let value = literal
            .parse::<f32>()
            .map_err(|e| format!("Parse [{section}] {key}={raw}: {e}"))?;
        if !value.is_finite() {
            return Err(format!("Non-finite [{section}] {key}={raw}"));
        }
        Ok(value.to_bits())
    }

    /// Read the last scalar assignment and preserve the previous layer for absent keys.
    fn number(
        config: &FConfigFile,
        section: &str,
        key: &str,
        fallback: u32,
    ) -> Result<u32, String> {
        let values = config.values(section, key);
        let Some(raw) = values.last() else {
            return Ok(fallback);
        };
        let value = raw.split(';').next().unwrap_or_default().trim();
        if value.eq_ignore_ascii_case("true") {
            return Ok(1);
        }
        if value.eq_ignore_ascii_case("false") {
            return Ok(0);
        }
        value
            .parse()
            .map_err(|e| format!("Parse [{section}] {key}={raw}: {e}"))
    }

    /// Select a GI group from saved editor or game settings.
    pub fn load_state(&mut self, config: &FConfigFile) -> Result<(), String> {
        let aa = Self::number(
            config,
            "ScalabilityGroups",
            "sg.AntiAliasingQuality",
            self.anti_aliasing_quality,
        )
        .map_err(|e| format!("Read anti-aliasing scalability: {e}"))?
        .min(4);
        if aa != self.anti_aliasing_quality {
            self.anti_aliasing_quality = aa;
            self.fxaa_quality = [0, 1, 3, 4, 5][aa as usize];
        }
        let level = Self::number(
            config,
            "ScalabilityGroups",
            "sg.GlobalIlluminationQuality",
            self.global_illumination_quality,
        )
        .map_err(|e| format!("Read GI scalability level: {e}"))?
        .min(4);
        let post = Self::number(
            config,
            "ScalabilityGroups",
            "sg.PostProcessQuality",
            self.post_process_quality,
        )
        .map_err(|e| format!("Read post process quality: {e}"))?
        .min(4);
        let shadow = Self::number(
            config,
            "ScalabilityGroups",
            "sg.ShadowQuality",
            self.volumetric_fog.shadow_quality,
        )
        .map_err(|e| format!("Read fog quality group: {e}"))?
        .min(4);
        if shadow != self.volumetric_fog.shadow_quality {
            self.volumetric_fog = FVolumetricFogSettings::for_shadow_quality(shadow);
        }
        if post != self.post_process_quality {
            self.post_process_quality = post;
            self.bloom_quality = if post < 2 { 4 } else { 5 };
            self.filter_scale_milli = [600, 700, 800, 1000, 1000][post as usize];
        }
        if level != self.global_illumination_quality {
            *self = Self {
                volumetric_fog: self.volumetric_fog,
                surface_cache: self.surface_cache,
                hardware_ray_tracing: self.hardware_ray_tracing,
                lumen_tracing: self.lumen_tracing,
                keep_cached_probes: self.keep_cached_probes,
                radiance_cache_force_full_update: self.radiance_cache_force_full_update,
                temporary_atlas_downsample_factor: self.temporary_atlas_downsample_factor,
                radiance_cache_downsample_distance: self.radiance_cache_downsample_distance,
                force_uniform_trace_tile_level: self.force_uniform_trace_tile_level,
                clipmap_world_extent: self.clipmap_world_extent,
                reprojection_radius_scale: self.reprojection_radius_scale,
                spatial_filter_probes: self.spatial_filter_probes,
                spatial_filter_max_radiance_hit_angle: self.spatial_filter_max_radiance_hit_angle,
                radiance_cache_max_frames_accumulated: self.radiance_cache_max_frames_accumulated,
                gather: self.gather,
                eye_adaptation: self.eye_adaptation,
                anti_aliasing_quality: self.anti_aliasing_quality,
                anti_aliasing_method: self.anti_aliasing_method,
                editor_primitive_samples: self.editor_primitive_samples,
                fxaa_quality: self.fxaa_quality,
                upscale_quality: self.upscale_quality,
                upscale_softness_bits: self.upscale_softness_bits,
                post_process_quality: self.post_process_quality,
                bloom_quality: self.bloom_quality,
                filter_scale_milli: self.filter_scale_milli,
                global_illumination_quality: level,
                diffuse_indirect: level >= 2,
                stochastic_interpolation: level < 3,
                history_fix: level >= 3,
                trace_budget: match level {
                    4 => 350,
                    3 => 150,
                    _ => 100,
                },
                octahedron_resolution: if level == 4 { 16 } else { 8 },
                downsample_factor: match level {
                    4 => 8,
                    3 => 16,
                    _ => 32,
                },
            };
        }
        Ok(())
    }

    /// Resolve scalability CVars in a single layer without modifying project files.
    pub fn apply_section(&mut self, config: &FConfigFile, section: &str) -> Result<(), String> {
        let read = |name: &str, default| {
            Self::number(config, section, name, default)
                .map_err(|e| format!("Resolve Lumen quality: {e}"))
        };
        self.volumetric_fog = self
            .volumetric_fog
            .layered(config, section)
            .map_err(|e| format!("Resolve fog settings: {e}"))?;
        self.radiance_cache_force_full_update = read(
            "r.Lumen.RadianceCache.ForceFullUpdate",
            u32::from(self.radiance_cache_force_full_update),
        )
        .map_err(|e| format!("Resolve full probe refresh: {e}"))?
            != 0;
        self.temporary_atlas_downsample_factor = read(
            "r.Lumen.RadianceCache.TemporaryAtlasDownsampleFactor",
            self.temporary_atlas_downsample_factor,
        )
        .map_err(|e| format!("Resolve temporary probe allocation: {e}"))?
        .clamp(1, 1024);
        self.clipmap_world_extent = Self::scalar(
            config,
            section,
            "r.Lumen.ScreenProbeGather.RadianceCache.ClipmapWorldExtent",
            self.clipmap_world_extent,
        )
        .map_err(|e| format!("Resolve radiance clipmap extent: {e}"))?;
        self.reprojection_radius_scale = Self::scalar(
            config,
            section,
            "r.Lumen.ScreenProbeGather.RadianceCache.ReprojectionRadiusScale",
            self.reprojection_radius_scale,
        )
        .map_err(|e| format!("Resolve probe reprojection radius: {e}"))?;
        if self.clipmap_world_extent() <= 0. || self.reprojection_radius_scale() <= 0. {
            return Err(format!("Invalid radiance cache geometry in {section}"));
        }
        self.radiance_cache_downsample_distance = Self::scalar(
            config,
            section,
            "r.Lumen.RadianceCache.DownsampleDistanceFromCamera",
            self.radiance_cache_downsample_distance,
        )
        .map_err(|e| format!("Resolve probe downsampling distance: {e}"))?;
        let key = "r.Lumen.RadianceCache.ForceUniformTraceTileLevel";
        if let Some(raw) = config.values(section, key).last() {
            self.force_uniform_trace_tile_level = raw
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<i32>()
                .map_err(|e| format!("Parse [{section}] {key}={raw}: {e}"))?;
        }
        self.keep_cached_probes = read(
            "r.Lumen.ScreenProbeGather.RadianceCache.NumFramesToKeepCachedProbes",
            self.keep_cached_probes,
        )
        .map_err(|e| format!("Read probe lifetime: {e}"))?;
        self.spatial_filter_probes = read(
            "r.Lumen.RadianceCache.SpatialFilterProbes",
            u32::from(self.spatial_filter_probes),
        )
        .map_err(|e| format!("Read spatial filter mode: {e}"))?
            != 0;
        self.spatial_filter_max_radiance_hit_angle = Self::scalar(
            config,
            section,
            "r.Lumen.RadianceCache.SpatialFilterMaxRadianceHitAngle",
            self.spatial_filter_max_radiance_hit_angle,
        )
        .map_err(|e| format!("Read probe angular rejection: {e}"))?;
        self.radiance_cache_max_frames_accumulated = Self::scalar(
            config,
            section,
            "r.Lumen.RadianceCache.MaxFramesAccumulated",
            self.radiance_cache_max_frames_accumulated,
        )
        .map_err(|e| format!("Read radiance cache history length: {e}"))?;
        self.lumen_tracing = self
            .lumen_tracing
            .layered(config, section)
            .map_err(|e| format!("Configure Lumen sky and fog: {e}"))?;
        self.hardware_ray_tracing = self
            .hardware_ray_tracing
            .layered(config, section)
            .map_err(|e| format!("Resolve Lumen hardware ray tracing: {e}"))?;
        self.surface_cache = self
            .surface_cache
            .layered(config, section)
            .map_err(|e| format!("Read Lumen surface cache settings: {e}"))?;
        self.eye_adaptation = self
            .eye_adaptation
            .layered(config, section)
            .map_err(|e| format!("Resolve eye adaptation settings: {e}"))?;
        self.gather = self
            .gather
            .layered(config, section)
            .map_err(|e| format!("Resolve screen probe settings: {e}"))?;
        let requested = Self::number(
            config,
            section,
            "r.MSAA.CompositingSampleCount",
            self.editor_primitive_samples,
        )
        .map_err(|e| format!("Read editor sample count: {e}"))?;
        self.editor_primitive_samples = requested.clamp(1, 8).next_power_of_two();
        self.upscale_quality =
            Self::number(config, section, "r.Upscale.Quality", self.upscale_quality)
                .map_err(|e| format!("Read upscale quality: {e}"))?
                .min(5);
        if let Some(raw) = config.values(section, "r.Upscale.Softness").last() {
            let value = raw
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<f32>()
                .map_err(|e| format!("Parse upscale softness {raw}: {e}"))?;
            if !value.is_finite() {
                return Err(format!("Non-finite upscale softness {raw}"));
            }
            self.upscale_softness_bits = value.clamp(0., 1.).to_bits();
        }
        self.fxaa_quality = Self::number(config, section, "r.FXAA.Quality", self.fxaa_quality)
            .map_err(|e| format!("Read FXAA quality: {e}"))?
            .min(5);
        self.anti_aliasing_method = Self::number(
            config,
            section,
            "r.AntiAliasingMethod",
            self.anti_aliasing_method,
        )
        .map_err(|e| format!("Read anti-aliasing method: {e}"))?;
        self.bloom_quality = Self::number(config, section, "r.BloomQuality", self.bloom_quality)
            .map_err(|e| format!("Read bloom quality: {e}"))?
            .min(5);
        if let Some(raw) = config.values(section, "r.Filter.SizeScale").last() {
            let scale = raw
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .parse::<f32>()
                .map_err(|e| format!("Invalid filter scale {raw}: {e}"))?;
            if !scale.is_finite() {
                return Err(format!("Invalid filter scale {raw}"));
            }
            self.filter_scale_milli = (scale.clamp(0.1, 10.) * 1000.).round() as u32;
        }
        let enabled = read(
            "r.Lumen.DiffuseIndirect.Allow",
            u32::from(self.diffuse_indirect),
        )?;
        let budget = read(
            "r.Lumen.ScreenProbeGather.RadianceCache.NumProbesToTraceBudget",
            self.trace_budget,
        )?;
        let directions = read(
            "r.Lumen.ScreenProbeGather.TracingOctahedronResolution",
            self.octahedron_resolution,
        )?;
        let spacing = read(
            "r.Lumen.ScreenProbeGather.DownsampleFactor",
            self.downsample_factor,
        )?;
        if directions == 0 || spacing == 0 {
            return Err(format!("Invalid probe grid in [{section}]"));
        }
        let stochastic = read(
            "r.Lumen.ScreenProbeGather.StochasticInterpolation",
            u32::from(self.stochastic_interpolation),
        )?;
        let history_fix = read(
            "r.Lumen.ScreenProbeGather.HistoryFix",
            u32::from(self.history_fix),
        )?;
        self.stochastic_interpolation = stochastic != 0;
        self.history_fix = history_fix != 0;
        self.trace_budget = budget;
        self.diffuse_indirect = enabled != 0;
        self.octahedron_resolution = directions;
        self.downsample_factor = spacing;
        Ok(())
    }

    /// Apply a mounted base or project scalability layer for the active quality group.
    pub fn apply_group(&mut self, config: &FConfigFile) -> Result<(), String> {
        let aa = match self.anti_aliasing_quality {
            4 => "Cine".to_owned(),
            level => level.to_string(),
        };
        self.apply_section(config, &format!("AntiAliasingQuality@{aa}"))
            .map_err(|e| format!("Apply anti-aliasing group {aa}: {e}"))?;
        let shadow = match self.volumetric_fog.shadow_quality {
            4 => "Cine".to_owned(),
            level => level.to_string(),
        };
        self.volumetric_fog = self
            .volumetric_fog
            .layered(config, &format!("ShadowQuality@{shadow}"))
            .map_err(|e| format!("Apply fog quality {shadow}: {e}"))?;
        let post = match self.post_process_quality {
            4 => "Cine".to_owned(),
            n => n.to_string(),
        };
        self.apply_section(config, &format!("PostProcessQuality@{post}"))
            .map_err(|e| format!("Apply post process group {post}: {e}"))?;
        let level = match self.global_illumination_quality {
            4 => "Cine".to_owned(),
            n => n.to_string(),
        };
        self.apply_section(config, &format!("GlobalIlluminationQuality@{level}"))
            .map_err(|e| format!("Apply GI group {level}: {e}"))
    }

    /// Load native configuration layers once at startup and when switching projects.
    pub fn load(project: Option<&Path>, editor: bool) -> Result<Self, String> {
        let mut settings = Self::default();
        let root = project.and_then(Path::parent);
        if let Some(dir) = root {
            let layers = if editor {
                [
                    "Config/DefaultEditorSettings.ini",
                    "Saved/Config/WindowsEditor/EditorSettings.ini",
                ]
            } else {
                [
                    "Config/DefaultGameUserSettings.ini",
                    "Saved/Config/Windows/GameUserSettings.ini",
                ]
            };
            for layer in layers {
                if let Some(config) = FConfigFile::optional(&dir.join(layer))
                    .map_err(|e| format!("Load {layer}: {e}"))?
                {
                    settings
                        .load_state(&config)
                        .map_err(|e| format!("Apply {layer}: {e}"))?;
                }
            }
        }
        let engine = std::env::var_os("UE_ENGINE_DIR").map(std::path::PathBuf::from);
        for path in [
            engine.map(|dir| dir.join("Config/BaseScalability.ini")),
            root.map(|dir| dir.join("Config/DefaultScalability.ini")),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(config) =
                FConfigFile::optional(&path).map_err(|e| format!("Read scalability: {e}"))?
            {
                settings
                    .apply_group(&config)
                    .map_err(|e| format!("Apply {}: {e}", path.display()))?;
            }
        }
        if let Some(dir) = root
            && let Some(config) = FConfigFile::optional(&dir.join("Config/DefaultEngine.ini"))
                .map_err(|e| format!("Load renderer overrides: {e}"))?
        {
            for section in [
                "/Script/Engine.RendererSettings",
                "SystemSettings",
                "ConsoleVariables",
            ] {
                settings
                    .apply_section(&config, section)
                    .map_err(|e| format!("Apply project [{section}]: {e}"))?;
            }
        }
        Ok(settings)
    }

    /// Scale the group budget by the post-process volume's final gather update speed.
    pub fn probe_budget(&self, speed: f32) -> u32 {
        (self.trace_budget as f32 * speed.clamp(0.5, 4.)).round() as u32
    }
}
