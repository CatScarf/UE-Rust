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

struct FSection {
    spatial: ue_engine::material_compiler::FFirstPersonMaterial,
    enabled: bool,
    range: std::ops::Range<usize>,
    colors: Option<Vec<[f32; 3]>>,
    textured: bool,
}

struct FSurface {
    component: usize,
    skin: FSkinnedMeshObjectCPUSkin,
    sections: Vec<FSection>,
}

type FPrimitiveState = Option<([f32; 3], [f32; 3], u64)>;

struct FDepthGeometry {
    depth: Option<FRHIMeshDepth>,
    visible: Vec<FPrimitiveState>,
}

pub struct FSkeletalMeshSceneProxy {
    surfaces: Vec<FSurface>,
    indices: Arc<[u32]>,
    materials: Arc<[rhi::FRHIMeshSection]>,
    vertex_count: usize,
    scene: Option<FDepthGeometry>,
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
        indices: &mut Vec<u32>,
        materials: &mut Vec<rhi::FRHIMeshSection>,
        count: &mut usize,
    ) -> Result<Self, String> {
        let (model, colors) = mesh
            .render_model(content)
            .map_err(|e| format!("Render model: {e}"))?;
        let skin =
            FSkinnedMeshObjectCPUSkin::new(&model).map_err(|e| format!("Skin cache: {e}"))?;
        let base = u32::try_from(*count).map_err(|e| format!("Mesh base: {e}"))?;
        *count += skin.vertices().len();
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
            sections.push(FSection {
                spatial,
                enabled: !section.disabled && section.triangles != 0,
                range,
                colors: cached,
                textured: texture.is_some(),
            });
            if section.disabled || section.triangles == 0 {
                continue;
            }
            let start = section.base_index;
            let triangles = model
                .lod0
                .indices
                .get(start..start + section.triangles * 3)
                .ok_or("Missing character triangles")?;
            materials.push(rhi::FRHIMeshSection {
                first: u32::try_from(indices.len()).map_err(|e| format!("Index start: {e}"))?,
                count: u32::try_from(triangles.len()).map_err(|e| format!("Index count: {e}"))?,
                texture,
            });
            for &i in triangles {
                indices.push(base.checked_add(i).ok_or("Character index overflow")?)
            }
        }
        Ok(Self {
            component,
            skin,
            sections,
        })
    }

    /// Stream camera-relative posed vertices while retaining the immutable index range.
    fn append(
        &mut self,
        mesh: &USkeletalMeshComponent<'_>,
        view: &FSceneView,
        lens: FLens,
        lighting: &FLighting,
        out: &mut Vec<FSimpleElementVertex>,
    ) -> Result<(), String> {
        let vertices = self
            .skin
            .skin_vertices(mesh.transforms())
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
            for (index, v) in slice.iter().enumerate() {
                let relative = transform
                    .position(v.position.map(f64::from))
                    .map(|n| n as f32);
                let position = if first {
                    let corrected = lens.position(relative, view.forward);
                    let alpha = section
                        .spatial
                        .interpolation_alpha(relative, object, view.origin);
                    std::array::from_fn(|i| relative[i] + (corrected[i] - relative[i]) * alpha)
                } else {
                    relative
                };
                let normal = transform
                    .rotation
                    .rotate(std::array::from_fn(|i| {
                        f64::from(v.tangent_z[i]) * reciprocal[i]
                    }))
                    .map(|x| x as f32);
                let length = dot(normal, normal).sqrt().max(f32::EPSILON);
                let [b, g, r, _] = v.color;
                let base = if section.textured {
                    [1.; 3]
                } else {
                    section
                        .colors
                        .as_ref()
                        .map(|values| values[index])
                        .unwrap_or_else(|| [r, g, b].map(|c| f32::from(c) / 255.))
                };
                let color = lighting.diffuse(normal.map(|n| n / length), base);
                out.push(FSimpleElementVertex {
                    position,
                    uv: v.uv,
                    color,
                    id: [0; 4],
                });
            }
        }
        Ok(())
    }
}

impl FDepthGeometry {
    /// Cache the session's static opaque geometry until actor visibility changes.
    fn load(
        view: &FSceneView,
        world: &UWorld,
        visible: Vec<FPrimitiveState>,
    ) -> Result<Self, String> {
        let stream =
            base_pass::collect(view, world).map_err(|e| format!("Opaque depth mesh: {e}"))?;
        let depth = (!stream.indices.is_empty()).then(|| FRHIMeshDepth {
            vertices: stream.vertices.into(),
            indices: stream.indices.into(),
            transform: [[0.; 4]; 4],
        });
        Ok(Self { depth, visible })
    }

    /// Translate world-space depth geometry into the same reversed-Z projection as the pawn.
    fn project(&self, origin: [f32; 3], transform: [[f32; 4]; 4]) -> Option<FRHIMeshDepth> {
        let mut depth = self.depth.clone()?;
        depth.transform = transform;
        let [x, y, z] = origin;
        let [a, b, c, d] = transform;
        depth.transform[3] = std::array::from_fn(|i| d[i] - x * a[i] - y * b[i] - z * c[i]);
        Some(depth)
    }
}

impl FSkeletalMeshSceneProxy {
    /// Load the visible owner meshes and retain one combined index buffer for this possession.
    pub fn new(animation: &FCharacterAnimation<'_>, content: &Path) -> Result<Self, String> {
        let mut indices = Vec::new();
        let mut surfaces = Vec::new();
        let mut materials = Vec::new();
        let mut vertex_count = 0;
        for (index, mesh) in animation.components().enumerate() {
            if mesh.visible_to(true) {
                let surface = FSurface::load(
                    index,
                    mesh,
                    content,
                    &mut indices,
                    &mut materials,
                    &mut vertex_count,
                )
                .map_err(|e| format!("Owner mesh {}: {e}", mesh.mesh.name))?;
                surfaces.push(surface)
            }
        }
        Ok(Self {
            surfaces,
            indices: indices.into(),
            materials: materials.into(),
            vertex_count,
            scene: None,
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
        let r = view.rect;
        if self.indices.is_empty() || view.parallel || r.width() <= 0 || r.height() <= 0 {
            return Ok(None);
        }
        if near <= 0. || !near.is_finite() {
            return Err("Invalid game near plane".into());
        }
        let rect = [r.min.x, r.min.y, r.max.x, r.max.y];
        let mut transform = FHitProxyMesh::projection(view, rect);
        transform[3][2] = near;
        let visible = world.actors.iter().enumerate().map(|(i, a)| {
            if !a.visible || view.hidden(world, i) {
                return None;
            }
            let revision = world
                .geometry
                .as_ref()
                .and_then(|g| g.components.get(i)?.as_ref())
                .map_or(0, |m| m.position_revision());
            Some((a.location, a.size, revision))
        });
        if self
            .scene
            .as_ref()
            .is_none_or(|s| s.visible.iter().copied().ne(visible.clone()))
        {
            self.scene = Some(
                FDepthGeometry::load(view, world, visible.collect())
                    .map_err(|e| format!("Character depth: {e}"))?,
            )
        }
        let scene_depth = self
            .scene
            .as_ref()
            .and_then(|s| s.project(view.origin, transform));
        let lighting = FLighting::new(view, world);
        let lens =
            FLens::from_animation(animation).map_err(|e| format!("Camera projection: {e}"))?;
        let mut vertices = Vec::with_capacity(self.vertex_count);
        for surface in &mut self.surfaces {
            let mesh = animation
                .components()
                .nth(surface.component)
                .ok_or("Changed player mesh list")?;
            surface
                .append(mesh, view, lens, &lighting, &mut vertices)
                .map_err(|e| format!("Pose stream: {e}"))?;
        }
        if vertices.len() != self.vertex_count {
            return Err("Incomplete skinned mesh stream".into());
        }
        let mut masks = Vec::with_capacity(self.materials.len());
        for surface in &self.surfaces {
            let mesh = animation
                .components()
                .nth(surface.component)
                .ok_or("Missing masked component")?;
            let center = mesh.component_to_world().position(mesh.mesh.origin);
            let object = std::array::from_fn(|i| (center[i] - f64::from(view.origin[i])) as f32);
            for section in surface.sections.iter().filter(|s| s.enabled) {
                masks.push(first_person::FMask {
                    program: &section.spatial,
                    object,
                    origin: view.origin,
                    first: mesh.first_person(),
                })
            }
        }
        let draw =
            first_person::FMaskedDraw::build(&self.indices, &self.materials, &masks, &mut vertices)
                .map_err(|e| format!("Player opacity: {e}"))?;
        if draw.indices.is_empty() {
            return Ok(None);
        }
        Ok(Some(FRHIMeshPreview {
            rect,
            regions: vec![rect],
            scene_depth,
            vertices: vertices.into(),
            indices: draw.indices,
            sections: draw.sections,
            transform,
        }))
    }
}
