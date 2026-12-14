use super::{base_pass, hit_proxy_rendering::FHitProxyMesh};
use rhi::{FRHIMeshDepth, FRHIMeshPreview, FSimpleElementVertex};
use std::{path::Path, sync::Arc};
use ue_engine::{
    FSceneView, UWorld,
    skeletal_mesh_component::{FCharacterAnimation, USkeletalMeshComponent},
    skinned_mesh_cpu_skinning::FSkinnedMeshObjectCPUSkin,
};

#[path = "FirstPersonRendering.rs"]
mod first_person;
#[path = "SceneVisibility.rs"]
mod visibility;

struct FSection {
    spatial: ue_engine::material_compiler::FFirstPersonMaterial,
    triangles: Vec<[u32; 3]>,
    range: std::ops::Range<usize>,
    colors: Option<Vec<[f32; 3]>>,
    texture: Option<Arc<rhi::FRHIMeshTexture>>,
}

struct FSurface {
    component: usize,
    skin: FSkinnedMeshObjectCPUSkin,
    sections: Vec<FSection>,
    visibility: visibility::FSectionVisibility,
}

#[derive(Clone, Copy, PartialEq)]
struct FPrimitiveState {
    actor: usize,
    mesh: u64,
    revision: u64,
    location: [f32; 3],
    size: [f32; 3],
}

#[derive(Default)]
struct FDepthGroup {
    keys: Vec<FPrimitiveState>,
    stream: Option<rhi::FRHIDepthStream>,
}

#[derive(Default)]
struct FDepthGeometry {
    stationary: FDepthGroup,
    moving: FDepthGroup,
}

#[derive(Default)]
pub struct FSkeletalMeshSceneProxy {
    surfaces: Vec<FSurface>,
    scene: FDepthGeometry,
}

#[derive(Clone, Copy)]
struct FLens {
    correction: f32,
    scale: f32,
}

impl FLens {
    /// Derive the lateral correction from the scene and owner half-angle tangents.
    fn from_animation(animation: &FCharacterAnimation<'_>) -> Result<Self, String> {
        let Some(camera) = animation.components().find_map(|mesh| mesh.camera()) else {
            return Ok(Self {
                correction: 1.,
                scale: 1.,
            });
        };
        let tangent = |angle: f32| (angle.to_radians() * 0.5).tan();
        let scene = camera.field_of_view;
        let owner = camera.first_person_field_of_view.unwrap_or(scene);
        let scale = camera.first_person_scale.unwrap_or(1.);
        if !(0. < scene && scene < 180. && 0. < owner && owner < 180. && scale > 0.) {
            return Err(format!("Invalid first-person lens {scene}/{owner}/{scale}"));
        }
        Ok(Self {
            correction: tangent(scene) / tangent(owner),
            scale,
        })
    }

    /// Apply FOV correction to the rejection of the camera-relative vertex from its view axis.
    fn position(self, v: [f32; 3], forward: [f32; 3]) -> [f32; 3] {
        let depth = dot(v, forward);
        std::array::from_fn(|i| {
            let axial = depth * forward[i];
            (axial + (v[i] - axial) * self.correction) * self.scale
        })
    }
}

/// Compute a view-space projection or a Lambert cosine.
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

struct FLighting {
    direct: Vec<([f32; 3], [f32; 3])>,
    sky: Vec<([f32; 3], [f32; 3])>,
    exposure: f32,
}

impl FLighting {
    /// Collect visible directional and sky irradiance once for the posed draw.
    fn new(view: &FSceneView, world: &UWorld) -> Self {
        let mut direct = Vec::new();
        let mut sky = Vec::new();
        if let Some(scene) = &world.partition {
            for light in &scene.lights {
                if light.visible && light.affects_world && !view.hidden(world, light.owner) {
                    direct.push((light.direction, light.irradiance()))
                }
            }
            for light in &scene.sky_lights {
                if light.visible && light.affects_world && !view.hidden(world, light.owner) {
                    sky.push((light.radiance(1., [1.; 3]), light.radiance(-1., [0.; 3])))
                }
            }
        }
        Self {
            direct,
            sky,
            exposure: view.post_process.auto_exposure_bias.exp2(),
        }
    }

    /// Shade the imported section color using the deformed world normal.
    fn diffuse(&self, normal: [f32; 3], base: [f32; 3]) -> [u8; 4] {
        let mut irradiance = [0.; 3];
        for (direction, energy) in &self.direct {
            let cosine = dot(normal, *direction).max(0.) * std::f32::consts::FRAC_1_PI;
            for i in 0..3 {
                irradiance[i] += cosine * energy[i]
            }
        }
        let hemi = (normal[2] + 1.) * 0.5;
        for (up, down) in &self.sky {
            for i in 0..3 {
                irradiance[i] += up[i] * hemi + down[i] * (1. - hemi)
            }
        }
        let mut out = [255; 4];
        for i in 0..3 {
            let value = if self.direct.is_empty() && self.sky.is_empty() {
                base[i]
            } else {
                base[i] * irradiance[i] * self.exposure
            };
            let linear = value.clamp(0., 1.);
            let srgb = if linear <= 0.0031308 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1. / 2.4) - 0.055
            };
            out[i] = (srgb * 255.).round() as u8;
        }
        out
    }
}

impl FSurface {
    /// Append each enabled section once, preserving the mesh's imported index order.
    fn load(
        component: usize,
        mesh: &USkeletalMeshComponent<'_>,
        content: &Path,
    ) -> Result<Self, String> {
        let (model, colors) = mesh
            .render_model(content)
            .map_err(|e| format!("Render model: {e}"))?;
        let skin =
            FSkinnedMeshObjectCPUSkin::new(&model).map_err(|e| format!("Skin cache: {e}"))?;
        let mut sections = Vec::new();
        let mut textures = Vec::with_capacity(colors.len());
        for color in &colors {
            let texture = color
                .as_ref()
                .map(|material| material.base_color_texture())
                .transpose()
                .map_err(|e| format!("Build section texture: {e}"))?
                .flatten();
            textures.push(texture.map(|data| {
                Arc::new(rhi::FRHIMeshTexture {
                    extent: data.extent,
                    levels: data.mips,
                })
            }));
        }
        for section in &model.lod0.sections {
            if section.disabled || section.triangles == 0 {
                continue;
            }
            let start = section.base_vertex;
            let range = start..start + section.vertices.len();
            let texture = textures.get(section.material_index).cloned().flatten();
            let cached = colors
                .get(section.material_index)
                .and_then(Option::as_ref)
                .filter(|_| texture.is_none())
                .map(|material| material.sample(section.vertices.iter().map(|v| v.uvs[0])))
                .transpose()
                .map_err(|e| format!("Sample section {}: {e}", section.material_index))?;
            let spatial = colors
                .get(section.material_index)
                .and_then(Option::as_ref)
                .map(|material| material.first_person.clone())
                .unwrap_or_default();
            let start = section.base_index;
            let end = section
                .triangles
                .checked_mul(3)
                .and_then(|n| n.checked_add(start))
                .ok_or("Invalid owner triangle range")?;
            let source = model
                .lod0
                .indices
                .get(start..end)
                .ok_or("Missing owner triangles")?;
            let mut triangles = Vec::with_capacity(section.triangles);
            let base = u32::try_from(range.start).map_err(|e| format!("Section base: {e}"))?;
            for tri in source.as_chunks::<3>().0 {
                if tri.iter().any(|&i| !range.contains(&(i as usize))) {
                    return Err("Owner index outside section".into());
                }
                triangles.push(tri.map(|i| i - base));
            }
            sections.push(FSection {
                spatial,
                range,
                texture,
                colors: cached,
                triangles,
            });
        }
        Ok(Self {
            component,
            visibility: Default::default(),
            skin,
            sections,
        })
    }

    /// Clip the posed surface in projection space before shading and streaming referenced vertices.
    fn append(
        &mut self,
        mesh: &USkeletalMeshComponent<'_>,
        view: &FSceneView,
        lens: FLens,
        lighting: &FLighting,
        frustum: &visibility::FViewFrustum,
        out: &mut visibility::FVisibleMesh,
    ) -> Result<(), String> {
        let vertices = self
            .skin
            .skin_positions_and_normals(mesh.transforms())
            .map_err(|e| format!("Deform {}: {e}", mesh.mesh.name))?;
        let mut transform = mesh.component_to_world();
        for i in 0..3 {
            transform.translation[i] -= f64::from(view.origin[i])
        }
        let first = mesh.first_person();
        let object = transform.position(mesh.mesh.origin).map(|v| v as f32);
        let reciprocal = transform.safe_scale_reciprocal();
        for section in &self.sections {
            let slice = vertices
                .get(section.range.clone())
                .ok_or("Missing section vertices")?;
            let mask = first_person::FMask {
                program: &section.spatial,
                object,
                origin: view.origin,
                first,
            };
            let positions = slice.iter().map(|v| {
                let relative = transform
                    .position(v.position.map(f64::from))
                    .map(|n| n as f32);
                if first {
                    let corrected = lens.position(relative, view.forward);
                    let alpha = section
                        .spatial
                        .interpolation_alpha(relative, object, view.origin);
                    std::array::from_fn(|i| relative[i] + (corrected[i] - relative[i]) * alpha)
                } else {
                    relative
                }
            });
            self.visibility.project(positions, frustum, &mask);
            self.visibility
                .gather(section, &mask, out, |index, position| {
                    let v = &slice[index];
                    let normal = transform
                        .rotation
                        .rotate(std::array::from_fn(|i| {
                            f64::from(v.tangent_z[i]) * reciprocal[i]
                        }))
                        .map(|x| x as f32);
                    let length = dot(normal, normal).sqrt().max(f32::EPSILON);
                    let [b, g, r, _] = v.color;
                    let base = if section.texture.is_some() {
                        [1.; 3]
                    } else {
                        section
                            .colors
                            .as_ref()
                            .map(|values| values[index])
                            .unwrap_or_else(|| [r, g, b].map(|c| f32::from(c) / 255.))
                    };
                    let color = lighting.diffuse(normal.map(|n| n / length), base);
                    FSimpleElementVertex {
                        position,
                        uv: v.uv,
                        color,
                        id: [0; 4],
                    }
                })
                .map_err(|e| format!("Gather visible triangles: {e}"))?;
        }
        Ok(())
    }
}

impl FDepthGroup {
    /// Reuse the entire stream until its exact set of world-space primitives changes.
    fn update(
        &mut self,
        view: &FSceneView,
        world: &UWorld,
        keys: Vec<FPrimitiveState>,
    ) -> Result<(), String> {
        if self.keys == keys {
            return Ok(());
        }
        if keys.is_empty() {
            self.keys.clear();
            self.stream = None;
            return Ok(());
        }
        let stream = base_pass::collect_primitives(view, world, |i| {
            keys.binary_search_by_key(&i, |key| key.actor).is_ok()
        })
        .map_err(|e| format!("Depth primitive set: {e}"))?;
        self.stream = if stream.indices.is_empty() {
            None
        } else {
            let indices = self
                .stream
                .as_ref()
                .filter(|old| *old.indices == stream.indices[..])
                .map_or_else(|| stream.indices.into(), |old| old.indices.clone());
            Some(rhi::FRHIDepthStream {
                vertices: stream.vertices.into(),
                indices,
            })
        };
        self.keys = keys;
        Ok(())
    }
}

impl FDepthGeometry {
    /// Separate animated components before indexing so a pose change never invalidates the static map.
    fn update(&mut self, view: &FSceneView, world: &UWorld) -> Result<(), String> {
        let mut fixed = Vec::with_capacity(self.stationary.keys.len());
        let mut dynamic = Vec::with_capacity(self.moving.keys.len());
        for (i, a) in world.actors.iter().enumerate() {
            if !a.visible || view.hidden(world, i) {
                continue;
            }
            let (mesh, revision, moving) = if let Some(geometry) = &world.geometry {
                let Some(Some(shape)) = geometry.components.get(i) else {
                    continue;
                };
                (
                    shape.render_id(),
                    shape.position_revision(),
                    shape.has_component_motion() || shape.position_revision() != 0,
                )
            } else {
                (0, 0, false)
            };
            let key = FPrimitiveState {
                actor: i,
                mesh,
                revision,
                location: a.location,
                size: a.size,
            };
            if moving {
                dynamic.push(key)
            } else {
                fixed.push(key)
            }
        }
        self.stationary
            .update(view, world, fixed)
            .map_err(|e| format!("Stationary depth: {e}"))?;
        self.moving
            .update(view, world, dynamic)
            .map_err(|e| format!("Moving depth: {e}"))
    }

    /// Translate both depth streams into the current camera's reversed-Z projection.
    fn project(&self, [x, y, z]: [f32; 3], mut transform: [[f32; 4]; 4]) -> Option<FRHIMeshDepth> {
        let stationary = self.stationary.stream.clone();
        let moving = self.moving.stream.clone();
        if stationary.is_none() && moving.is_none() {
            return None;
        }
        let [a, b, c, d] = transform;
        transform[3] = std::array::from_fn(|i| d[i] - x * a[i] - y * b[i] - z * c[i]);
        Some(FRHIMeshDepth {
            stationary,
            moving,
            transform,
        })
    }
}

impl FSkeletalMeshSceneProxy {
    /// Bind owner-visible meshes and validate local triangle ranges once per possession.
    pub fn new(animation: &FCharacterAnimation<'_>, content: &Path) -> Result<Self, String> {
        let mut surfaces = Vec::new();
        for (index, mesh) in animation.components().enumerate() {
            if mesh.visible_to(true) {
                let surface = FSurface::load(index, mesh, content)
                    .map_err(|e| format!("Owner mesh {}: {e}", mesh.mesh.name))?;
                surfaces.push(surface)
            }
        }
        Ok(Self {
            surfaces,
            scene: Default::default(),
        })
    }

    /// Submit a new posed vertex stream and reuse stationary occluders as the camera moves.
    pub fn draw(
        &mut self,
        animation: &FCharacterAnimation<'_>,
        world: &UWorld,
        view: &FSceneView,
        near: f32,
    ) -> Result<Option<FRHIMeshPreview>, String> {
        self.draw_with_geometry(animation, world, view, near, |_| Ok(()))
            .map_err(|e| format!("Pose draw: {e}"))
    }

    /// Gather attached renderers before converting the shared stream into immutable RHI buffers.
    pub fn draw_with_geometry(
        &mut self,
        animation: &FCharacterAnimation<'_>,
        world: &UWorld,
        view: &FSceneView,
        near: f32,
        extra: impl FnOnce(&mut rhi::FRHIMeshBatch) -> Result<(), String>,
    ) -> Result<Option<FRHIMeshPreview>, String> {
        self.draw_dynamic(Some(animation), world, view, near, extra)
            .map_err(|e| format!("Character geometry: {e}"))
    }

    /// Share the depth-tested geometry stream with cameras that have no visible pawn.
    pub fn draw_dynamic(
        &mut self,
        animation: Option<&FCharacterAnimation<'_>>,
        world: &UWorld,
        view: &FSceneView,
        near: f32,
        extra: impl FnOnce(&mut rhi::FRHIMeshBatch) -> Result<(), String>,
    ) -> Result<Option<FRHIMeshPreview>, String> {
        let r = view.rect;
        if view.parallel || r.width() <= 0 || r.height() <= 0 {
            return Ok(None);
        }
        if near <= 0. || !near.is_finite() {
            return Err("Invalid game near plane".into());
        }
        let rect = [r.min.x, r.min.y, r.max.x, r.max.y];
        let mut transform = FHitProxyMesh::projection(view, rect);
        transform[3][2] = near;

        let mut draw = visibility::FVisibleMesh::default();
        if let Some(animation) = animation {
            let lighting = FLighting::new(view, world);
            let lens =
                FLens::from_animation(animation).map_err(|e| format!("Camera projection: {e}"))?;
            let frustum = visibility::FViewFrustum::new(transform);
            for surface in &mut self.surfaces {
                let mesh = animation
                    .components()
                    .nth(surface.component)
                    .ok_or("Changed player mesh list")?;
                surface
                    .append(mesh, view, lens, &lighting, &frustum, &mut draw)
                    .map_err(|e| format!("Pose stream: {e}"))?;
            }
        }
        extra(&mut draw).map_err(|e| format!("Attached geometry: {e}"))?;
        if draw.indices.is_empty() {
            return Ok(None);
        }
        self.scene
            .update(view, world)
            .map_err(|e| format!("Character depth: {e}"))?;
        let scene_depth = self.scene.project(view.origin, transform);
        Ok(Some(FRHIMeshPreview {
            rect,
            regions: vec![rect],
            scene_depth,
            vertices: draw.vertices.into(),
            indices: draw.indices.into(),
            sections: draw.sections.into(),
            transform,
        }))
    }
}
