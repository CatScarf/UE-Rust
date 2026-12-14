use crate::FParticle;
use core_uobject::package::FPackage;
use rhi::{ERHIMeshBlend, FRHIMeshBatch, FRHIMeshSection, FRHIMeshTexture, FSimpleElementVertex};
use std::{collections::BTreeMap, path::Path, sync::Arc};
use ue_core::paths::FContentMounts;
use ue_engine::{FSceneView, material_compiler::FParticleSpriteMaterial};

struct FSpriteResource {
    material: FParticleSpriteMaterial,
    auxiliary: Vec<Arc<FRHIMeshTexture>>,
    cube: Option<Arc<FRHIMeshTexture>>,
    texture: Arc<FRHIMeshTexture>,
}

impl FSpriteResource {
    /// Resolve the renderer's material import through the same mounts used for system assets.
    fn load(content: &Path, name: &str, side: usize) -> Result<Self, String> {
        let mounts = FContentMounts::read(content).map_err(|e| format!("Sprite mounts: {e}"))?;
        let path = mounts
            .resolve(name)
            .map_err(|e| format!("Resolve sprite: {e}"))?
            .ok_or_else(|| format!("Missing sprite material {name}"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Read sprite package {name}: {e}"))?;
        let mut material =
            FParticleSpriteMaterial::read_mounted(&bytes, &package, &|path| mounts.resolve(path))
                .map_err(|e| format!("Compile {name}: {e}"))?;
        if let Some(pixel) = &mut material.pixel {
            let mut images = std::mem::take(&mut pixel.textures)
                .into_iter()
                .map(|texture| {
                    Arc::new(FRHIMeshTexture {
                        extent: texture.extent,
                        levels: texture.mips,
                    })
                });
            let texture = images
                .next()
                .ok_or("Dynamic sprite requires a sampled texture")?;
            let auxiliary = images.collect();
            let cube = pixel.cube.take().map(|texture| {
                Arc::new(FRHIMeshTexture {
                    extent: texture.extent,
                    levels: texture.mips,
                })
            });
            return Ok(Self {
                texture,
                auxiliary,
                cube,
                material,
            });
        }
        let texture =
            Self::texture(&material, side).map_err(|e| format!("Bake sprite {name}: {e}"))?;
        Ok(Self {
            material,
            texture,
            auxiliary: Vec::new(),
            cube: None,
        })
    }

    /// Bind the authored blend mode without changing opaque depth writes.
    fn draw(&self) -> (Arc<FRHIMeshTexture>, ERHIMeshBlend) {
        let blend = if self.material.pixel.is_some() || self.material.sub_uv == Some(true) {
            ERHIMeshBlend::SubUV {
                fade: self.material.depth_fade,
                translucent: self.material.translucent,
            }
        } else if let Some(distance) = self.material.depth_fade {
            ERHIMeshBlend::DepthFade {
                distance,
                translucent: self.material.translucent,
            }
        } else if self.material.translucent {
            ERHIMeshBlend::Translucent
        } else {
            ERHIMeshBlend::Additive
        };
        (self.texture.clone(), blend)
    }

    /// Share the complete mip chain across all components using this material.
    fn texture(
        material: &FParticleSpriteMaterial,
        side: usize,
    ) -> Result<Arc<FRHIMeshTexture>, String> {
        let image = material
            .bake(side)
            .map_err(|e| format!("Evaluate sprite: {e}"))?;
        Ok(Arc::new(FRHIMeshTexture {
            extent: image.extent,
            levels: image.mips,
        }))
    }
}

#[derive(Default)]
pub struct FNiagaraRendererSprites {
    resources: BTreeMap<String, FSpriteResource>,
}

impl FNiagaraRendererSprites {
    /// Grow the resident material grid only when a larger projected sprite requires it.
    pub(crate) fn resource(
        &mut self,
        content: &Path,
        name: &str,
        extent: f32,
    ) -> Result<(Arc<FRHIMeshTexture>, ERHIMeshBlend), String> {
        let side = (extent.ceil().clamp(4., 2048.) as usize).next_power_of_two();
        if let Some(resource) = self.resources.get_mut(name) {
            if resource.material.pixel.is_none() && side > resource.texture.extent[0] as usize {
                resource.texture = FSpriteResource::texture(&resource.material, side)
                    .map_err(|e| format!("Resize sprite {name}: {e}"))?;
            }
            return Ok(resource.draw());
        }
        let resource = FSpriteResource::load(content, name, side)
            .map_err(|e| format!("Load sprite renderer: {e}"))?;
        let texture = resource.draw();
        self.resources.insert(name.into(), resource);
        Ok(texture)
    }

    /// Derive sprite tangents from the renderer's alignment and the particle's view direction.
    fn tangents(p: &FParticle, view: &FSceneView, center: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        if p.velocity_aligned {
            let unit = |v: [f32; 3]| {
                let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
                (length > f32::EPSILON).then(|| v.map(|x| x / length))
            };
            if let Some(direction) = unit(p.velocity) {
                let axis = std::array::from_fn(|i| {
                    let j = (i + 1) % 3;
                    let k = (i + 2) % 3;
                    center[k] * direction[j] - center[j] * direction[k]
                });
                if let Some(right) = unit(axis) {
                    return (right, direction.map(|v| -v));
                }
            }
        }
        let (sin, cos) = p.rotation.to_radians().sin_cos();
        let right = std::array::from_fn(|i| view.right[i] * cos - view.up[i] * sin);
        let down = std::array::from_fn(|i| -view.right[i] * sin - view.up[i] * cos);
        (right, down)
    }

    /// Expand the centered quad into two triangles with a shared diagonal.
    fn quad(p: &FParticle, view: &FSceneView, frame: &mut FRHIMeshBatch) -> Result<f32, String> {
        let center: [f32; 3] = std::array::from_fn(|j| p.position[j] - view.origin[j]);
        let depth = center
            .iter()
            .zip(view.forward)
            .map(|(a, b)| a * b)
            .sum::<f32>();
        let [w, h] = p.size;
        if depth <= 0. || w == 0. || h == 0. || p.color[3] <= 0. {
            return Ok(0.);
        }
        let [columns, rows] = p.atlas.map(u32::from);
        let interpolation = FSimpleElementVertex::sub_uv(p.atlas, p.sub_image)
            .map_err(|e| format!("SubUV coordinates: {e}"))?;
        let frame_index = p.sub_image.floor() as u32;
        let (right, down) = Self::tangents(p, view, center);
        let color = p.color.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        let first =
            u32::try_from(frame.vertices.len()).map_err(|e| format!("Sprite vertex index: {e}"))?;
        if first > u32::MAX - 4 {
            return Err("Sprite vertex overflow".into());
        }
        for uv in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            let x = (uv[0] - 0.5) * w;
            let y = (uv[1] - 0.5) * h;
            let position = std::array::from_fn(|j| center[j] + right[j] * x + down[j] * y);
            frame.vertices.push(FSimpleElementVertex {
                position,
                uv: [
                    (uv[0] + (frame_index % columns) as f32) / columns as f32,
                    (uv[1] + (frame_index / columns) as f32) / rows as f32,
                ],
                color,
                id: interpolation,
            });
        }
        frame.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        Ok(view.focal * (w.abs() * columns as f32).max(h.abs() * rows as f32) / depth)
    }

    /// Accumulate one indexed sprite section per material after the solid depth passes.
    pub fn append(
        &mut self,
        content: &Path,
        view: &FSceneView,
        batches: &BTreeMap<String, Vec<FParticle>>,
        frame: &mut FRHIMeshBatch,
    ) -> Result<(), String> {
        self.append_lit(content, view, batches, frame, |_, _, _| {
            Err("Lit sprites require scene lighting".into())
        })
        .map_err(|e| format!("Draw unlit sprites: {e}"))
    }

    /// Share the lighting grid across sprite materials while keeping the renderer dependency external.
    pub fn append_lit(
        &mut self,
        content: &Path,
        view: &FSceneView,
        batches: &BTreeMap<String, Vec<FParticle>>,
        frame: &mut FRHIMeshBatch,
        mut lighting: impl FnMut([f32; 3], [f32; 3], f32) -> Result<[f32; 3], String>,
    ) -> Result<(), String> {
        for (name, batch) in batches {
            let first_vertex = frame.vertices.len();
            let start = frame.indices.len();
            let mut extent = 0_f32;
            let mut visible = Vec::new();
            for particle in batch {
                let size = Self::quad(particle, view, frame)
                    .map_err(|e| format!("Expand particle {}: {e}", particle.id))?;
                if size > 0. {
                    visible.push(particle)
                }
                extent = extent.max(size);
            }
            if frame.indices.len() == start {
                continue;
            }
            let (texture, blend) = self
                .resource(content, name, extent)
                .map_err(|e| format!("Resolve particle material: {e}"))?;
            if let Some(intensity) = self.resources.get(name).and_then(|r| r.material.lighting) {
                let normal = view.forward.map(|v| -v);
                for vertex in &mut frame.vertices[first_vertex..] {
                    let position = std::array::from_fn(|i| view.origin[i] + vertex.position[i]);
                    let irradiance = lighting(position, normal, intensity)
                        .map_err(|e| format!("Light sprite {name}: {e}"))?;
                    for (channel, light) in vertex.color[..3].iter_mut().zip(irradiance) {
                        if !light.is_finite() {
                            return Err(format!("Nonfinite lighting for {name}"));
                        }
                        *channel = (f32::from(*channel) * light).round().clamp(0., 255.) as u8;
                    }
                }
            }
            let resource = self.resources.get(name).ok_or("Missing resident sprite")?;
            if let Some(pixel) = &resource.material.pixel {
                let mut first = u32::try_from(start).map_err(|e| format!("Particle range: {e}"))?;
                let stride = rhi::FRHIParticleMaterial::parameter_stride(&pixel.instructions);
                for particles in visible.chunks((1024 - 2 - pixel.instructions.len()) / stride) {
                    let count = particles.len() as u32 * 6;
                    let mut constants =
                        Vec::with_capacity(2 + pixel.instructions.len() + stride * particles.len());
                    constants.push([
                        pixel.instructions.len() as f32,
                        particles[0].game_time,
                        f32::from(pixel.interpolate) + if stride > 1 { 2. } else { 0. },
                        view.focal,
                    ]);
                    constants.push(pixel.outputs);
                    constants.extend_from_slice(&pixel.instructions);
                    for particle in particles {
                        constants.push(particle.dynamic);
                        if stride == 1 {
                            continue;
                        }
                        let center = std::array::from_fn(|i| particle.position[i] - view.origin[i]);
                        let (right, down) = Self::tangents(particle, view, center);
                        for (axis, w) in [center, right, down].into_iter().zip(view.origin) {
                            constants.push([axis[0], axis[1], axis[2], w]);
                        }
                        let [w, h] = particle.size;
                        let [cols, rows] = particle.atlas.map(f32::from);
                        constants.push([w, h, cols, rows]);
                    }
                    let shader = rhi::FRHIParticleMaterial {
                        constants,
                        auxiliary: resource.auxiliary.clone(),
                        cube: resource.cube.clone(),
                        refractive: pixel.outputs[3] > 0.,
                    };
                    shader
                        .validate(count)
                        .map_err(|e| format!("Sprite draw {name}: {e}"))?;
                    frame.sections.push(FRHIMeshSection {
                        first,
                        count,
                        blend,
                        texture: Some(texture.clone()),
                        particle: Some(shader),
                    });
                    first = first
                        .checked_add(count)
                        .ok_or("Dynamic sprite index overflow")?;
                }
                continue;
            }
            frame.sections.push(FRHIMeshSection {
                particle: None,
                first: u32::try_from(start).map_err(|e| format!("Sprite start: {e}"))?,
                count: u32::try_from(frame.indices.len() - start)
                    .map_err(|e| format!("Sprite count: {e}"))?,
                texture: Some(texture),
                blend,
            });
        }
        Ok(())
    }
}
