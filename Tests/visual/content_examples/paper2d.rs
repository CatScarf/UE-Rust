use std::{collections::BTreeSet, path::Path};
use ue_engine::{UWorld, body::UBodySetup, paper2d::UPaperSprite};

pub const MAP: &str = "/Game/Maps/Misc/Paper2D";

#[derive(Default)]
struct FPaperSummary {
    sprite_actors: usize,
    flipbook_actors: usize,
    has_tinted: bool,
    custom_materials: bool,
    bound_textures: BTreeSet<String>,
}

/// Verify serialized PaperSpriteCollision convex hulls via BodySetup export.
fn check_collision_sprite(content: &Path) -> Result<usize, String> {
    let col_path = content.join("ExampleContent/Paper2D/Sprites/PaperSpriteCollision.uasset");
    let col_bytes =
        std::fs::read(&col_path).map_err(|e| format!("Read {}: {e}", col_path.display()))?;
    let col_pkg = core_uobject::package::FPackage::read(&col_bytes)
        .map_err(|e| format!("Collision package: {e}"))?;
    let col_sprite = UPaperSprite::read(&col_bytes)?;
    let hulls = UBodySetup::read(&col_bytes, &col_pkg)?.hulls;
    if col_sprite.body_setup_export <= 0 || hulls.len() < 30 {
        return Err(format!(
            "Unexpected sprite collision hull count {}",
            hulls.len()
        ));
    }
    Ok(hulls.len())
}

/// Record compiled surface status and MID texture parameter bindings on a Paper2D actor.
fn inspect_gpu_surfaces(
    owner: usize,
    label: &str,
    world: &UWorld,
    summary: &mut FPaperSummary,
) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("Missing Paper2D level")?;
    let scene = world.geometry.as_ref().ok_or("Missing Paper2D geometry")?;
    let gpu = scene
        .components
        .get(owner)
        .and_then(|c| c.as_ref())
        .ok_or_else(|| format!("Unbuilt Paper2D GPU component on {label}"))?;
    for s in gpu.sections() {
        if let Some(Err(e)) = &s.surface {
            return Err(format!("Paper2D surface failure on {label}: {e}"));
        }
        if let Some(id) = s.dynamic_material
            && let Some(mid) = level.material_instances.get(&id)
        {
            for param in &mid.parameters {
                if let ue_engine::materials::FMaterialParameterValue::Texture(Some(path)) =
                    &param.value
                {
                    summary.bound_textures.insert(path.clone());
                }
            }
        }
    }
    Ok(())
}

/// Record Paper2D component geometry, tints, custom materials, and compiled GPU surfaces.
fn inspect_paper_actor(
    owner: usize,
    label: &str,
    is_sprite: bool,
    world: &UWorld,
    summary: &mut FPaperSummary,
) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("Missing Paper2D level")?;
    let comp = level
        .attached
        .get(&owner)
        .and_then(|items| items.iter().find(|c| c.procedural.is_some()))
        .ok_or_else(|| format!("Missing Paper2D procedural section on {label}"))?;
    let section = comp
        .procedural
        .as_ref()
        .and_then(|p| p.sections().first())
        .ok_or("Empty Paper2D section")?;
    if section.triangles().is_empty() {
        return Err(format!("Zero sprite triangles on {label}"));
    }
    summary.has_tinted |= section
        .vertices()
        .iter()
        .any(|v| v.color != [255; 4] && v.color[0] == 255 && v.color[1] <= 32);
    summary.custom_materials |= comp
        .overrides
        .iter()
        .flatten()
        .flatten()
        .any(|m| m.contains("CustomSpriteMaterial"));
    inspect_gpu_surfaces(owner, label, world, summary)?;
    if is_sprite {
        summary.sprite_actors += 1;
    } else {
        summary.flipbook_actors += 1;
    }
    Ok(())
}

/// Assert Paper2D showcase metrics after iterating level actors.
fn verify_summary(summary: &FPaperSummary, hulls: usize) -> Result<(), String> {
    if summary.sprite_actors < 20 || summary.flipbook_actors < 3 {
        return Err(format!(
            "Incomplete Paper2D actors sprites={} flipbooks={}",
            summary.sprite_actors, summary.flipbook_actors
        ));
    }
    if !summary.has_tinted || !summary.custom_materials {
        return Err(format!(
            "Missing Paper2D showcase coverage tint={} custom={}",
            summary.has_tinted, summary.custom_materials
        ));
    }
    for expected in [
        "UE_LOGO_CARD",
        "T_UnrealLogo",
        "T_JazzIdle_D",
        "T_Jazzrun_D",
    ] {
        if !summary.bound_textures.iter().any(|t| t.contains(expected)) {
            return Err(format!(
                "Missing Paper2D SpriteTexture {expected} in {:?}",
                summary.bound_textures
            ));
        }
    }
    eprintln!(
        "Paper2D parity verified: sprites={} flipbooks={} hulls={} textures={}",
        summary.sprite_actors,
        summary.flipbook_actors,
        hulls,
        summary.bound_textures.len()
    );
    Ok(())
}

/// Verify Paper2D sprites, flipbooks, collision hulls, tints, and sampler textures load cleanly.
pub fn run(content: &Path, world: &UWorld) -> Result<(), String> {
    let hull_count = check_collision_sprite(content)?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing Paper2D partition")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing Paper2D persistent level")?;
    if !level.component_errors.is_empty() {
        return Err(format!(
            "Paper2D component errors: {:?}",
            level.component_errors
        ));
    }
    let mut summary = FPaperSummary::default();
    for (owner, actor) in partition.actors.iter().enumerate() {
        let is_sprite = actor.class == "PaperSpriteActor";
        let is_flipbook = actor.class == "PaperFlipbookActor" || actor.class == "BP_Flipbook_C";
        if is_sprite || is_flipbook {
            inspect_paper_actor(owner, &actor.label, is_sprite, world, &mut summary)?;
        }
    }
    verify_summary(&summary, hull_count)
}
