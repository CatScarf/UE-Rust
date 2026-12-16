use crate::compiled_data::{ENiagaraSimTarget, FNiagaraDataSetCompiledData};
use crate::data_set_accessor::{FNiagaraDataSetAccessor, FNiagaraDataSetAccessorInt32};

/// Vertex factory attribute slot indices matching UE `ENiagaraDecalVFLayout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ENiagaraDecalVFLayout {
    Position = 0,
    Orientation = 1,
    Size = 2,
    Color = 3,
    Fade = 4,
    Num = 5,
}

/// Data source mode for decal rendering (one per particle or one for the emitter).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraDecalSourceMode {
    #[default]
    Particles,
    Emitter,
}

/// Decal renderer configuration matching UE `UNiagaraDecalRendererProperties`.
#[derive(Clone, Debug)]
pub struct UNiagaraDecalRendererProperties {
    pub material_path: String,
    pub source_mode: ENiagaraDecalSourceMode,
    pub renderer_visibility: i32,
    pub decal_screen_size_fade: f32,
    pub b_is_enabled: bool,
    pub b_debug_draw: bool,
    pub position_binding: String,
    pub decal_orientation_binding: String,
    pub decal_size_binding: String,
    pub decal_fade_binding: String,
    pub decal_sort_order_binding: String,
    pub decal_color_binding: String,
    pub decal_visible_binding: String,
    pub renderer_visibility_tag_binding: String,
    pub position_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub orientation_accessor: FNiagaraDataSetAccessor<[f32; 4]>,
    pub size_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub fade_accessor: FNiagaraDataSetAccessor<f32>,
    pub sort_order_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub color_accessor: FNiagaraDataSetAccessor<[f32; 4]>,
    pub visible_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub visibility_tag_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub b_sort_order_per_particle: bool,
}

impl Default for UNiagaraDecalRendererProperties {
    /// Construct decal renderer properties with UE 6 default attribute bindings.
    fn default() -> Self {
        Self {
            material_path: String::new(),
            source_mode: ENiagaraDecalSourceMode::Particles,
            renderer_visibility: 0,
            decal_screen_size_fade: 0.0,
            b_is_enabled: true,
            b_debug_draw: false,
            position_binding: "Position".to_string(),
            decal_orientation_binding: "DecalOrientation".to_string(),
            decal_size_binding: "DecalSize".to_string(),
            decal_fade_binding: "DecalFade".to_string(),
            decal_sort_order_binding: "UniqueID".to_string(),
            decal_color_binding: "Color".to_string(),
            decal_visible_binding: "DecalVisible".to_string(),
            renderer_visibility_tag_binding: "RibbonID".to_string(),
            position_accessor: FNiagaraDataSetAccessor::default(),
            orientation_accessor: FNiagaraDataSetAccessor::default(),
            size_accessor: FNiagaraDataSetAccessor::default(),
            fade_accessor: FNiagaraDataSetAccessor::default(),
            sort_order_accessor: FNiagaraDataSetAccessorInt32::default(),
            color_accessor: FNiagaraDataSetAccessor::default(),
            visible_accessor: FNiagaraDataSetAccessorInt32::default(),
            visibility_tag_accessor: FNiagaraDataSetAccessorInt32::default(),
            b_sort_order_per_particle: false,
        }
    }
}

impl UNiagaraDecalRendererProperties {
    /// Return default decal orientation matching `FRotator3f(-90, 0, 90).Quaternion()`.
    pub fn default_orientation() -> [f32; 4] {
        // Pitch = -90 deg (Y), Yaw = 0 deg (Z), Roll = 90 deg (X)
        let half = std::f32::consts::FRAC_PI_4;
        let sp = (-half).sin();
        let cp = (-half).cos();
        let sr = half.sin();
        let cr = half.cos();
        // UE FRotator::Quaternion with Yaw=0: X = cr*sp*0 - sr*cp*0 -> compute exact UE formula
        let x = cr * sp * 0.0 - sr * cp;
        let y = -cr * sp;
        let z = -sr * sp;
        let w = cr * cp;
        let inv = (x * x + y * y + z * z + w * w).sqrt().recip();
        [x * inv, y * inv, z * inv, w * inv]
    }

    /// Return default decal size `(50, 50, 50)` matching UE 6.
    pub fn default_decal_size() -> [f32; 3] {
        [50.0, 50.0, 50.0]
    }

    /// Return default decal fade `1.0`.
    pub fn default_decal_fade() -> f32 {
        1.0
    }

    /// Return default decal sort order `0`.
    pub fn default_decal_sort_order() -> i32 {
        0
    }

    /// Return default decal visibility (`true`).
    pub fn default_decal_visible() -> bool {
        true
    }

    /// Return whether a simulation target is supported (both CPU and GPU are supported).
    pub fn is_sim_target_supported(&self, _target: ENiagaraSimTarget) -> bool {
        true
    }

    /// Bind all dataset accessors against `compiled_data` and detect per-particle sort order.
    pub fn cache_from_compiled_data(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
    ) {
        self.position_accessor
            .init(compiled_data, &self.position_binding);
        self.orientation_accessor
            .init(compiled_data, &self.decal_orientation_binding);
        self.size_accessor
            .init(compiled_data, &self.decal_size_binding);
        self.fade_accessor
            .init(compiled_data, &self.decal_fade_binding);
        self.sort_order_accessor
            .init(compiled_data, &self.decal_sort_order_binding);
        self.color_accessor
            .init(compiled_data, &self.decal_color_binding);
        self.visible_accessor
            .init(compiled_data, &self.decal_visible_binding);
        self.visibility_tag_accessor
            .init(compiled_data, &self.renderer_visibility_tag_binding);

        self.b_sort_order_per_particle = self.sort_order_accessor.is_valid()
            && self.decal_sort_order_binding != "UniqueID"
            && self.decal_sort_order_binding != "Particles.UniqueID";
    }
}
