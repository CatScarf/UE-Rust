use render_core::FShaderParameters;
use std::sync::Arc;
use ue_engine::{FSceneView, UWorld};

type FMipChain = Arc<Vec<[f32; 4]>>;

struct FSprite {
    bounds: [f32; 4],
    depth: f32,
    texture: usize,
}

#[derive(Default)]
pub(super) struct FBatchedElements<'a> {
    textures: Vec<&'a FMipChain>,
    sprites: Vec<FSprite>,
    capacity: usize,
}

impl<'a> FBatchedElements<'a> {
    /// Keep the table extent and texture order stable as actors cross the frustum.
    pub(super) fn collect(view: &FSceneView, world: &'a UWorld) -> Self {
        let mut batch = Self::default();
        if !view.depth_test_sprites() {
            return batch;
        }
        for proxy in &world.editor_sprites {
            batch.capacity += 1;
            let texture = batch
                .textures
                .iter()
                .position(|other| Arc::ptr_eq(other, &proxy.mips))
                .unwrap_or_else(|| {
                    batch.textures.push(&proxy.mips);
                    batch.textures.len() - 1
                });
            if let Some((depth, rect)) = proxy.visible(view, world) {
                batch.sprites.push(FSprite {
                    depth,
                    texture,
                    bounds: [
                        rect.min.x as f32,
                        rect.min.y as f32,
                        rect.max.x as f32,
                        rect.max.y as f32,
                    ],
                });
            }
        }
        batch.sprites.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        batch
    }

    /// Reserve one directory entry followed by two float4 rows per actor.
    pub(super) fn row_count(&self) -> usize {
        usize::from(self.capacity != 0) + 2 * self.capacity
    }

    /// Point into the immutable texture tail without shifting the scene geometry.
    pub(super) fn upload(
        &self,
        data: &mut FShaderParameters,
        mut offset: usize,
    ) -> Result<usize, String> {
        if self.capacity == 0 {
            return Ok(offset);
        }
        let mut bases = Vec::with_capacity(self.textures.len());
        for mips in &self.textures {
            let index = u32::try_from(offset).map_err(|e| format!("Billboard offset: {e}"))?;
            bases.push(f32::from_bits(index));
            offset = offset
                .checked_add(mips.len())
                .ok_or("Billboard texture offset overflow")?;
        }
        data.push([self.sprites.len() as f32, 0., 0.], 0.);
        for sprite in &self.sprites {
            let [x, y, right, bottom] = sprite.bounds;
            data.push([x, y, right], bottom);
            data.push([sprite.depth, bases[sprite.texture], 0.], 0.);
        }
        for _ in self.sprites.len()..self.capacity {
            data.push([0.; 3], 0.);
            data.push([0.; 3], 0.);
        }
        Ok(offset)
    }

    /// Retain shared source mips across view changes without CPU pixel copies.
    pub(super) fn bind(&self, layout: &mut rhi::FRHISceneLayout<'a>) -> Result<(), String> {
        for texture in &self.textures {
            layout
                .texture(texture, 0..texture.len())
                .map_err(|e| format!("Bind billboard texture: {e}"))?;
        }
        Ok(())
    }
}

impl FBatchedElements<'_> {
    /// Collect editor arrow meshes in the translated coordinate system of the opaque stream.
    pub(super) fn arrows(
        view: &FSceneView,
        world: &UWorld,
        origin: [f32; 3],
    ) -> Vec<rhi::FSimpleElementVertex> {
        use ue_engine::{arrow::UArrowComponent, billboard::FSpriteCategory};
        let mut vertices = Vec::new();
        let (Some(partition), Some(flags)) = (&world.partition, view.sprite_visibility) else {
            return vertices;
        };
        if !view.depth_test_sprites() {
            return vertices;
        }
        let axes = view.view_axes();
        let project = |v: [f32; 3]| {
            axes.map(|axis| axis[0] as f32 * v[0] + axis[1] as f32 * v[1] + axis[2] as f32 * v[2])
        };
        let mut append = |color: u32, face: [ue_engine::arrow::FArrowVertex; 3]| {
            let [b, g, r, _] = color.to_le_bytes();
            vertices.extend(face.map(|v| {
                let [nx, ny, nz] =
                    project(v.normal).map(|n| ((n.clamp(-1., 1.) * 127.).round() as i8) as u8);
                let [x, y, _] = project(std::array::from_fn(|k| v.position[k] - view.origin[k]));
                rhi::FSimpleElementVertex {
                    position: std::array::from_fn(|k| v.position[k] - origin[k]),
                    color: [nx, ny, nz, 255],
                    uv: if view.parallel { [0.; 2] } else { [x, y] },
                    id: [r, g, b, 255],
                }
            }));
        };
        for (owner, actor) in partition.actors.iter().enumerate() {
            let authored = partition
                .persistent_level
                .as_ref()
                .and_then(|level| level.arrows.get(&owner));
            if authored.is_none()
                && !matches!(
                    actor.class.as_str(),
                    "DirectionalLight" | "SkyAtmosphere" | "PlayerStart"
                )
            {
                continue;
            }
            if view.hidden(world, owner)
                || FSpriteCategory::for_component(&actor.class, true)
                    .is_some_and(|group| !flags[group as usize])
            {
                continue;
            }
            if let Some(arrows) = authored {
                if let Some(&transform) = partition.transforms.get(owner) {
                    for arrow in arrows {
                        arrow.mesh(transform, view, |points| append(arrow.color, points));
                    }
                }
            } else if let Some(arrow) = UArrowComponent::for_actor(world, owner) {
                arrow.mesh(view, |points| append(arrow.color, points));
            }
        }
        vertices
    }
}
