use crate::paper_sprite::{UPaperSprite, read_floats, read_imported_field, read_object_array};
use crate::{PAPER_AXIS_X, PAPER_AXIS_Y, PAPER_AXIS_Z};
use core_uobject::{package::FPackage, property::FPropertyTag};
use procedural_mesh_component::{FProcMeshStreams, FProcMeshTangent, UProceduralMeshComponent};
use ue_core::archive::FArchive;

#[derive(Clone, Debug, PartialEq)]
pub struct UPaperSpriteComponent {
    pub source_sprite: Option<String>,
    pub sprite_color: [f32; 4],
    pub override_materials: Vec<Option<String>>,
}

impl Default for UPaperSpriteComponent {
    /// Match UPaperSpriteComponent default white tint and empty overrides.
    fn default() -> Self {
        Self {
            source_sprite: None,
            sprite_color: [1.; 4],
            override_materials: Vec::new(),
        }
    }
}

impl UPaperSpriteComponent {
    /// Parse SourceSprite, SpriteColor, and OverrideMaterials from component property tags.
    pub fn read_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let source_sprite = read_imported_field(package, tags, "SourceSprite")?;
        let sprite_color = read_sprite_color(tags, [1.; 4])?;
        let override_materials = match tags.iter().find(|t| t.name == "OverrideMaterials") {
            Some(tag) => read_object_array(package, tag)?,
            None => Vec::new(),
        };
        Ok(Self {
            source_sprite,
            sprite_color,
            override_materials,
        })
    }

    /// Resolve per-section materials by applying component OverrideMaterials over sprite defaults.
    pub fn resolve_materials(sprite: &UPaperSprite, overrides: &[Option<String>]) -> Vec<String> {
        sprite
            .material_slots()
            .into_iter()
            .enumerate()
            .map(|(i, default)| overrides.get(i).and_then(|o| o.clone()).unwrap_or(default))
            .collect()
    }

    /// Build indexed XZ-plane procedural sections from BakedRenderData and SpriteColor.
    pub fn to_procedural_mesh(
        sprite: &UPaperSprite,
        color: [f32; 4],
    ) -> Result<UProceduralMeshComponent, String> {
        let mut mesh = UProceduralMeshComponent::default();
        let total = sprite.baked_render_data.len();
        if total < 3 || !total.is_multiple_of(3) {
            return Ok(mesh);
        }
        let split = sprite.alternate_material_split_index;
        let has_split = split > 0 && (split as usize) < total && split % 3 == 0;
        let color_byte = linear_color_bytes(color);
        if has_split {
            let cut = split as usize;
            append_sprite_section(&mut mesh, 0, &sprite.baked_render_data[..cut], color_byte)?;
            append_sprite_section(&mut mesh, 1, &sprite.baked_render_data[cut..], color_byte)?;
        } else {
            append_sprite_section(&mut mesh, 0, &sprite.baked_render_data, color_byte)?;
        }
        Ok(mesh)
    }
}

/// Convert linear sprite RGBA color to UNORM byte channels matching UE DrawCall.Color.
pub fn linear_color_bytes(rgba: [f32; 4]) -> [u8; 4] {
    rgba.map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
}

/// Decode an optional FLinearColor SpriteColor property tag.
pub(crate) fn read_sprite_color(
    tags: &[FPropertyTag<'_>],
    default: [f32; 4],
) -> Result<[f32; 4], String> {
    let Some(tag) = tags.iter().find(|t| t.name == "SpriteColor") else {
        return Ok(default);
    };
    let rgba = read_floats::<4>(&mut FArchive::new(tag.data), "SpriteColor")?;
    if !rgba.iter().all(|v| v.is_finite()) {
        return Err("Nonfinite SpriteColor".into());
    }
    Ok(rgba)
}

/// Populate one procedural section from PaperSprite triangle vertices.
fn append_sprite_section(
    mesh: &mut UProceduralMeshComponent,
    slot: usize,
    verts: &[[f32; 4]],
    color: [u8; 4],
) -> Result<(), String> {
    let count = verts.len();
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let mut indices = Vec::with_capacity(count);
    for (i, &[px, py, u, v]) in verts.iter().enumerate() {
        positions.push([
            PAPER_AXIS_X[0] * f64::from(px) + PAPER_AXIS_Y[0] * f64::from(py),
            PAPER_AXIS_X[1] * f64::from(px) + PAPER_AXIS_Y[1] * f64::from(py),
            PAPER_AXIS_X[2] * f64::from(px) + PAPER_AXIS_Y[2] * f64::from(py),
        ]);
        uvs.push([f64::from(u), f64::from(v)]);
        indices.push(i as i32);
    }
    let normals = vec![PAPER_AXIS_Z; count];
    let tangents = vec![
        FProcMeshTangent {
            tangent_x: PAPER_AXIS_X,
            flip_tangent_y: true,
        };
        count
    ];
    let colors = vec![color; count];
    let streams = FProcMeshStreams {
        positions: &positions,
        normals: &normals,
        tangents: &tangents,
        colors: &colors,
        uv: [&uvs, &[], &[], &[]],
    };
    mesh.create_mesh_section(slot, streams, &indices, false)
}
