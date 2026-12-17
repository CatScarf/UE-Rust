use core_uobject::{package::FPackage, property::FPropertyTag};
use std::sync::Arc;
use ue_core::archive::FArchive;
use ue_core::color::FLinearColor;
use ue_core::transform::FTransform;

#[derive(Clone)]
pub struct UDecalComponent {
    pub owner: usize,
    pub decal_material: Option<String>,
    pub material_program: Option<Arc<crate::material_compiler::FMaterialProgram>>,
    pub sort_order: i32,
    pub fade_screen_size: f32,
    pub fade_start_delay: f32,
    pub fade_duration: f32,
    pub fade_in_duration: f32,
    pub fade_in_start_delay: f32,
    pub destroy_owner_after_fade: bool,
    pub decal_size: [f64; 3],
    pub decal_color: [f32; 4],
    pub visible: bool,
    pub hidden_in_game: bool,
    pub relative: FTransform,
    pub world_transform: FTransform,
    pub component_name: Option<String>,
}

impl Default for UDecalComponent {
    /// Initialize native UDecalComponent constructor defaults before applying overrides.
    fn default() -> Self {
        Self {
            owner: 0,
            decal_material: None,
            material_program: None,
            sort_order: 0,
            fade_screen_size: 0.01,
            fade_start_delay: 0.,
            fade_duration: 0.,
            fade_in_duration: 0.,
            fade_in_start_delay: 0.,
            destroy_owner_after_fade: true,
            decal_size: [128., 256., 256.],
            decal_color: [1., 1., 1., 1.],
            visible: true,
            hidden_in_game: false,
            relative: FTransform::identity(),
            world_transform: FTransform::identity(),
            component_name: None,
        }
    }
}

impl UDecalComponent {
    /// Compute the effective box-to-world transform including local DecalSize extents.
    pub fn box_transform(&self) -> FTransform {
        FTransform {
            rotation: self.world_transform.rotation,
            translation: self.world_transform.translation,
            scale: [
                self.world_transform.scale[0] * self.decal_size[0],
                self.world_transform.scale[1] * self.decal_size[1],
                self.world_transform.scale[2] * self.decal_size[2],
            ],
        }
    }

    /// Decode a Vector property encoded either as double-precision LWC or legacy float32.
    fn decode_vector(tag: &FPropertyTag<'_>) -> Result<[f64; 3], String> {
        let mut ar = FArchive::new(tag.data);
        if tag.data.len() == 24 {
            return ar
                .doubles::<3>()
                .map_err(|e| format!("Read decal vector64 {}: {e}", tag.name));
        }
        if tag.data.len() == 12 {
            let v = crate::materials::FMaterialParameterValue::components::<3>(tag.data)
                .map_err(|e| format!("Read decal vector32 {}: {e}", tag.name))?;
            return Ok(v.map(f64::from));
        }
        Err(format!(
            "Invalid decal vector payload length {} on {}",
            tag.data.len(),
            tag.name
        ))
    }

    /// Decode a LinearColor or Color property payload into linear RGBA floats.
    fn decode_color(tag: &FPropertyTag<'_>) -> Result<[f32; 4], String> {
        if tag.data.len() == 16 {
            return crate::materials::FMaterialParameterValue::components::<4>(tag.data)
                .map_err(|e| format!("Read decal linear color: {e}"));
        }
        if tag.data.len() == 4 {
            let rgba: [u8; 4] = tag
                .data
                .try_into()
                .map_err(|_| "Invalid decal BGRA color".to_owned())?;
            return Ok(FLinearColor::from_bgra(rgba).0);
        }
        Err(format!(
            "Invalid decal color payload length {}",
            tag.data.len()
        ))
    }

    /// Read a partition DecalActor root component by external actor GUID.
    pub fn read(
        bytes: &[u8],
        guid: [u32; 4],
        owner: usize,
        world_transform: FTransform,
    ) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Decal actor package: {e}"))?;
        let fields =
            crate::AActor::root_fields_in(&package, bytes, guid, "DecalActor", "DecalComponent")
                .map_err(|e| format!("Resolve DecalActor root: {e}"))?;
        Self::from_package(
            &package,
            owner,
            world_transform,
            FTransform::identity(),
            &fields,
            None,
        )
    }

    /// Construct a decal component from serialized property tags in its owning package.
    pub(crate) fn from_package(
        package: &FPackage,
        owner: usize,
        world_transform: FTransform,
        relative: FTransform,
        fields: &[FPropertyTag<'_>],
        component_name: Option<String>,
    ) -> Result<Self, String> {
        let mut component = Self {
            owner,
            relative,
            world_transform,
            component_name,
            ..Self::default()
        };
        component.apply_fields(package, fields)?;
        Ok(component)
    }

    /// Decode serialized UDecalComponent fields into this component.
    pub fn apply_fields(
        &mut self,
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in fields {
            match tag.name.as_str() {
                "DecalMaterial" => {
                    let index = tag
                        .object_index()
                        .map_err(|e| format!("Read DecalMaterial: {e}"))?;
                    self.decal_material = package
                        .imported_package(index)
                        .map_err(|e| format!("Resolve DecalMaterial: {e}"))?
                        .map(str::to_owned);
                }
                "SortOrder" => {
                    self.sort_order = FArchive::new(tag.data)
                        .i32("SortOrder")
                        .map_err(|e| format!("Read SortOrder: {e}"))?;
                }
                "FadeScreenSize" | "FadeStartDelay" | "FadeDuration" | "FadeInDuration"
                | "FadeInStartDelay" => {
                    let v = f32::from_le_bytes(
                        tag.data
                            .try_into()
                            .map_err(|e| format!("Read decal {}: {e}", tag.name))?,
                    );
                    if !v.is_finite() {
                        return Err(format!("Non-finite {} on decal", tag.name));
                    }
                    match tag.name.as_str() {
                        "FadeScreenSize" => self.fade_screen_size = v,
                        "FadeStartDelay" => self.fade_start_delay = v,
                        "FadeDuration" => self.fade_duration = v,
                        "FadeInDuration" => self.fade_in_duration = v,
                        _ => self.fade_in_start_delay = v,
                    }
                }
                "DecalSize" => {
                    self.decal_size = Self::decode_vector(tag)?;
                }
                "DecalColor" => {
                    self.decal_color = Self::decode_color(tag)?;
                }
                "bDestroyOwnerAfterFade" => self.destroy_owner_after_fade = tag.flags & 16 != 0,
                "bVisible" => self.visible = tag.flags & 16 != 0,
                "bHiddenInGame" => self.hidden_in_game = tag.flags & 16 != 0,
                _ => {}
            }
        }
        Ok(())
    }
}
