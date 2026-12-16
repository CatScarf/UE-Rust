use crate::FParticle;
use crate::data_set_accessor::FNiagaraDataSetAccessor;
use crate::dataset::FNiagaraDataBuffer;
use crate::gpu_sort_info::{ENiagaraSortMode, FNiagaraGPUSortInfo};
use crate::renderer::FNiagaraRenderer;
use crate::sprite_props as sprops;
use crate::sprite_props::{
    ENiagaraSpriteAlignment, ENiagaraSpriteFacingMode, ENiagaraSpriteNormalsMode,
};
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

    /// Derive orthonormal `(right, down, normal)` sprite quad axes across UE 6 facing modes.
    #[allow(clippy::too_many_arguments)]
    pub fn compute_sprite_basis(
        facing_mode: ENiagaraSpriteFacingMode,
        alignment: ENiagaraSpriteAlignment,
        particle_pos: [f32; 3],
        view_origin: [f32; 3],
        view_right: [f32; 3],
        view_up: [f32; 3],
        view_forward: [f32; 3],
        custom_facing: [f32; 3],
        custom_alignment: [f32; 3],
        velocity: [f32; 3],
        rotation_deg: f32,
        min_blend_dist: f32,
        max_blend_dist: f32,
    ) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let rel = sub3(particle_pos, view_origin);
        let to_cam = norm_or(scale3(rel, -1.0), scale3(view_forward, -1.0));
        let plane_normal = norm_or(scale3(view_forward, -1.0), [0.0, 0.0, 1.0]);
        let normal = match facing_mode {
            ENiagaraSpriteFacingMode::FaceCamera => to_cam,
            ENiagaraSpriteFacingMode::FaceCameraPlane => plane_normal,
            ENiagaraSpriteFacingMode::CustomFacingVector => norm_or(custom_facing, to_cam),
            ENiagaraSpriteFacingMode::FaceCameraPosition => to_cam,
            ENiagaraSpriteFacingMode::FaceCameraDistanceBlend => {
                let dist = len3(rel);
                let span = (max_blend_dist - min_blend_dist).max(1.0e-5);
                let alpha = ((dist - min_blend_dist) / span).clamp(0.0, 1.0);
                let blended = [
                    to_cam[0] + (plane_normal[0] - to_cam[0]) * alpha,
                    to_cam[1] + (plane_normal[1] - to_cam[1]) * alpha,
                    to_cam[2] + (plane_normal[2] - to_cam[2]) * alpha,
                ];
                norm_or(blended, to_cam)
            }
            ENiagaraSpriteFacingMode::Automatic => to_cam,
        };
        let aligned_up = match alignment {
            ENiagaraSpriteAlignment::VelocityAligned => unit_or(velocity),
            ENiagaraSpriteAlignment::CustomAlignment => unit_or(custom_alignment),
            _ => None,
        };
        if let Some(up_axis) = aligned_up {
            let right = norm_or(cross3(up_axis, normal), view_right);
            let down = scale3(norm_or(cross3(normal, right), up_axis), -1.0);
            return (right, down, normal);
        }
        let base_right = norm_or(cross3(view_up, normal), view_right);
        let base_up = norm_or(cross3(normal, base_right), view_up);
        let (sin, cos) = rotation_deg.to_radians().sin_cos();
        let right = [
            base_right[0] * cos - base_up[0] * sin,
            base_right[1] * cos - base_up[1] * sin,
            base_right[2] * cos - base_up[2] * sin,
        ];
        let down = [
            -base_right[0] * sin - base_up[0] * cos,
            -base_right[1] * sin - base_up[1] * cos,
            -base_right[2] * sin - base_up[2] * cos,
        ];
        (right, down, normal)
    }

    /// Compute shading normal according to `ENiagaraSpriteNormalsMode`.
    pub fn compute_sprite_normal(
        normals_mode: ENiagaraSpriteNormalsMode,
        particle_pos: [f32; 3],
        view_origin: [f32; 3],
        view_forward: [f32; 3],
        normals_center: [f32; 3],
        cylinder_unit_dir: [f32; 3],
    ) -> [f32; 3] {
        match normals_mode {
            ENiagaraSpriteNormalsMode::CameraFacing => {
                norm_or(sub3(view_origin, particle_pos), scale3(view_forward, -1.0))
            }
            ENiagaraSpriteNormalsMode::Spherical => {
                norm_or(sub3(particle_pos, normals_center), [0.0, 0.0, 1.0])
            }
            ENiagaraSpriteNormalsMode::Cylindrical => {
                let offset = sub3(particle_pos, normals_center);
                let axis = norm_or(cylinder_unit_dir, [0.0, 0.0, 1.0]);
                let proj = dot3(offset, axis);
                let radial = [
                    offset[0] - axis[0] * proj,
                    offset[1] - axis[1] * proj,
                    offset[2] - axis[2] * proj,
                ];
                norm_or(radial, [0.0, 0.0, 1.0])
            }
        }
    }

    /// Return whether a particle falls outside configured camera distance culling bounds.
    pub fn is_culled_by_camera_distance(
        props: &sprops::UNiagaraSpriteRendererProperties,
        particle_pos: [f32; 3],
        view_origin: [f32; 3],
    ) -> bool {
        if !props.b_enable_camera_distance_culling {
            return false;
        }
        let d_sq = len_sq3(sub3(particle_pos, view_origin));
        let min_sq = props.min_camera_distance * props.min_camera_distance;
        let max_sq = props.max_camera_distance * props.max_camera_distance;
        d_sq < min_sq || d_sq > max_sq
    }

    /// Sort and visibility-cull dataset particles for this sprite renderer.
    pub fn sort_and_cull_buffer(
        props: &sprops::UNiagaraSpriteRendererProperties,
        buffer: &FNiagaraDataBuffer,
        view_origin: [f32; 3],
        view_direction: [f32; 3],
        radix_sort_threshold: i32,
    ) -> Vec<i32> {
        let mut sort_info = FNiagaraGPUSortInfo {
            particle_count: buffer.get_num_instances() as i32,
            sort_mode: props.sort_mode,
            view_origin,
            view_direction,
            renderer_visibility: props.renderer_visibility,
            ..FNiagaraGPUSortInfo::default()
        };
        sort_info.set_sort_precision(props.sort_precision);

        let vf_vars = if props.sort_mode == ENiagaraSortMode::CustomAscending
            || props.sort_mode == ENiagaraSortMode::CustomDecending
        {
            props.renderer_layout_with_custom_sort.get_vf_variables_rt()
        } else {
            props
                .renderer_layout_without_custom_sort
                .get_vf_variables_rt()
        };
        if let Some(slot) = match props.sort_mode {
            ENiagaraSortMode::ViewDepth | ENiagaraSortMode::ViewDistance => {
                vf_vars.get(sprops::ENiagaraSpriteVFLayout::POSITION)
            }
            ENiagaraSortMode::CustomAscending | ENiagaraSortMode::CustomDecending => {
                vf_vars.get(sprops::ENiagaraSpriteVFLayout::CUSTOM_SORTING)
            }
            ENiagaraSortMode::None => None,
        } {
            sort_info.sort_attribute_offset = slot.get_encoded_dataset_offset();
        }
        if let Some(vis_idx) = buffer
            .compiled_data
            .variables
            .iter()
            .position(|v| v.name == props.renderer_visibility_tag_binding.get_name())
            && let Some(layout) = buffer.compiled_data.variable_layouts.get(vis_idx)
            && layout.get_num_int32_components() > 0
        {
            sort_info.b_enable_culling = true;
            sort_info.renderer_vis_tag_attribute_offset = layout.get_int32_component_start() as i32;
        }
        if sort_info.sort_mode == ENiagaraSortMode::None && !sort_info.b_enable_culling {
            return (0..buffer.get_num_instances() as i32).collect();
        }
        if sort_info.sort_attribute_offset == -1 && !sort_info.b_enable_culling {
            return (0..buffer.get_num_instances() as i32).collect();
        }
        FNiagaraRenderer::sort_and_cull_indices(&sort_info, buffer, radix_sort_threshold)
    }

    /// Generate sprite quad vertices directly from a compiled simulation dataset buffer.
    pub fn emit_quads_from_buffer(
        props: &sprops::UNiagaraSpriteRendererProperties,
        buffer: &FNiagaraDataBuffer,
        view: &FSceneView,
        frame: &mut FRHIMeshBatch,
        radix_sort_threshold: i32,
    ) -> Result<usize, String> {
        let mut pos_acc = FNiagaraDataSetAccessor::<[f32; 3]>::default();
        pos_acc.init(
            Some(&buffer.compiled_data),
            props.position_binding.get_name(),
        );
        let mut color_acc = FNiagaraDataSetAccessor::<[f32; 4]>::default();
        color_acc.init(Some(&buffer.compiled_data), props.color_binding.get_name());
        let mut size_acc = FNiagaraDataSetAccessor::<[f32; 2]>::default();
        size_acc.init(
            Some(&buffer.compiled_data),
            props.sprite_size_binding.get_name(),
        );
        let mut rot_acc = FNiagaraDataSetAccessor::<f32>::default();
        rot_acc.init(
            Some(&buffer.compiled_data),
            props.sprite_rotation_binding.get_name(),
        );
        let mut vel_acc = FNiagaraDataSetAccessor::<[f32; 3]>::default();
        vel_acc.init(
            Some(&buffer.compiled_data),
            props.velocity_binding.get_name(),
        );

        let pos_r = pos_acc.get_reader(Some(buffer));
        let col_r = color_acc.get_reader(Some(buffer));
        let size_r = size_acc.get_reader(Some(buffer));
        let rot_r = rot_acc.get_reader(Some(buffer));
        let vel_r = vel_acc.get_reader(Some(buffer));

        let indices = Self::sort_and_cull_buffer(
            props,
            buffer,
            view.origin,
            view.forward,
            radix_sort_threshold,
        );
        let mut emitted = 0usize;
        for raw_idx in indices {
            let idx = raw_idx as usize;
            let pos = pos_r.get_safe(idx, [0.0, 0.0, 0.0]);
            if Self::is_culled_by_camera_distance(props, pos, view.origin) {
                continue;
            }
            let particle = FParticle {
                id: idx as u32,
                age: 0.0,
                lifetime: 1.0,
                position: pos,
                velocity: vel_r.get_safe(idx, [0.0, 0.0, 0.0]),
                color: col_r.get_safe(idx, [1.0, 1.0, 1.0, 1.0]),
                size: size_r.get_safe(idx, [50.0, 50.0]),
                rotation: rot_r.get_safe(idx, 0.0),
                velocity_aligned: props.alignment == ENiagaraSpriteAlignment::VelocityAligned,
                atlas: [1, 1],
                sub_image: 0.0,
                dynamic: [0.0; 4],
                game_time: 0.0,
            };
            if Self::quad_with_props(&particle, props, view, frame)? > 0.0 {
                emitted += 1;
            }
        }
        Ok(emitted)
    }

    /// Derive sprite tangents from the renderer's alignment and the particle's view direction.
    fn tangents(p: &FParticle, view: &FSceneView, center: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        if p.velocity_aligned
            && let Some(direction) = unit_or(p.velocity)
        {
            let axis = cross3(center, direction);
            if let Some(right) = unit_or(axis) {
                return (right, direction.map(|v| -v));
            }
        }
        let (sin, cos) = p.rotation.to_radians().sin_cos();
        let right = std::array::from_fn(|i| view.right[i] * cos - view.up[i] * sin);
        let down = std::array::from_fn(|i| -view.right[i] * sin - view.up[i] * cos);
        (right, down)
    }

    /// Expand a particle quad using configured sprite facing and pivot properties.
    fn quad_with_props(
        p: &FParticle,
        props: &sprops::UNiagaraSpriteRendererProperties,
        view: &FSceneView,
        frame: &mut FRHIMeshBatch,
    ) -> Result<f32, String> {
        let center: [f32; 3] = std::array::from_fn(|j| p.position[j] - view.origin[j]);
        let depth = dot3(center, view.forward);
        let [w, h] = p.size;
        if depth <= 0. || w == 0. || h == 0. || p.color[3] <= 0. {
            return Ok(0.);
        }
        let [columns, rows] = p.atlas.map(u32::from);
        let interpolation = FSimpleElementVertex::sub_uv(p.atlas, p.sub_image)
            .map_err(|e| format!("SubUV coordinates: {e}"))?;
        let frame_index = p.sub_image.floor() as u32;
        let (right, down, _) = Self::compute_sprite_basis(
            props.facing_mode,
            props.alignment,
            p.position,
            view.origin,
            view.right,
            view.up,
            view.forward,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            p.velocity,
            p.rotation,
            props.min_facing_camera_blend_distance,
            props.max_facing_camera_blend_distance,
        );
        push_sprite_quad(
            center,
            right,
            down,
            p.size,
            props.pivot_in_uv_space,
            columns,
            rows,
            frame_index,
            p.color,
            interpolation,
            view.focal,
            depth,
            frame,
        )
    }

    /// Expand the centered quad into two triangles with a shared diagonal.
    fn quad(p: &FParticle, view: &FSceneView, frame: &mut FRHIMeshBatch) -> Result<f32, String> {
        let center: [f32; 3] = std::array::from_fn(|j| p.position[j] - view.origin[j]);
        let depth = dot3(center, view.forward);
        let [w, h] = p.size;
        if depth <= 0. || w == 0. || h == 0. || p.color[3] <= 0. {
            return Ok(0.);
        }
        let [columns, rows] = p.atlas.map(u32::from);
        let interpolation = FSimpleElementVertex::sub_uv(p.atlas, p.sub_image)
            .map_err(|e| format!("SubUV coordinates: {e}"))?;
        let frame_index = p.sub_image.floor() as u32;
        let (right, down) = Self::tangents(p, view, center);
        push_sprite_quad(
            center,
            right,
            down,
            p.size,
            [0.5, 0.5],
            columns,
            rows,
            frame_index,
            p.color,
            interpolation,
            view.focal,
            depth,
            frame,
        )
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
                    visible.push(particle);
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
            if resource.material.pixel.is_some() {
                emit_dynamic_sprite_sections(
                    resource, &visible, view, start, texture, blend, name, frame,
                )?;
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

#[allow(clippy::too_many_arguments)]
fn push_sprite_quad(
    center: [f32; 3],
    right: [f32; 3],
    down: [f32; 3],
    size: [f32; 2],
    pivot: [f32; 2],
    columns: u32,
    rows: u32,
    frame_index: u32,
    color_f: [f32; 4],
    interpolation: [u8; 4],
    focal: f32,
    depth: f32,
    frame: &mut FRHIMeshBatch,
) -> Result<f32, String> {
    let color = color_f.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    let first =
        u32::try_from(frame.vertices.len()).map_err(|e| format!("Sprite vertex index: {e}"))?;
    if first > u32::MAX - 4 {
        return Err("Sprite vertex overflow".into());
    }
    let [w, h] = size;
    for uv in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
        let x = (uv[0] - pivot[0]) * w;
        let y = (uv[1] - pivot[1]) * h;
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
    Ok(focal * (w.abs() * columns as f32).max(h.abs() * rows as f32) / depth)
}

#[allow(clippy::too_many_arguments)]
fn emit_dynamic_sprite_sections(
    resource: &FSpriteResource,
    visible: &[&FParticle],
    view: &FSceneView,
    start: usize,
    texture: Arc<FRHIMeshTexture>,
    blend: ERHIMeshBlend,
    name: &str,
    frame: &mut FRHIMeshBatch,
) -> Result<(), String> {
    let Some(pixel) = &resource.material.pixel else {
        return Ok(());
    };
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
            let (right, down) = FNiagaraRendererSprites::tangents(particle, view, center);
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
    Ok(())
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len_sq3(v: [f32; 3]) -> f32 {
    dot3(v, v)
}

fn len3(v: [f32; 3]) -> f32 {
    len_sq3(v).sqrt()
}

fn unit_or(v: [f32; 3]) -> Option<[f32; 3]> {
    let l = len3(v);
    (l > f32::EPSILON).then(|| [v[0] / l, v[1] / l, v[2] / l])
}

fn norm_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    unit_or(v).unwrap_or(fallback)
}
