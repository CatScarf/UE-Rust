use crate::FMeshParticle;
use crate::dataset::FNiagaraDataBuffer;
use crate::gpu_sort_info::{ENiagaraSortMode, FNiagaraGPUSortInfo};
use crate::mesh_props as mprops;
use crate::renderer::FNiagaraRenderer;
use core_uobject::package::FPackage;
use rhi::{FRHIMeshBatch, FRHIMeshSection, FRHIMeshTexture, FSimpleElementVertex};
use std::{collections::BTreeMap, path::Path, sync::Arc};
use ue_core::paths::FContentMounts;
use ue_engine::material_compiler::FMaterialCompiler;

struct FMeshData {
    vertices: Vec<([f32; 3], [f32; 2])>,
    texture: Arc<FRHIMeshTexture>,
    clip: Option<f32>,
}

impl FMeshData {
    /// Read a mounted mesh or material package with its original import table.
    fn read(mounts: &FContentMounts, path: &str) -> Result<(Vec<u8>, FPackage), String> {
        let file = mounts
            .resolve(path)
            .map_err(|e| format!("Resolve {path}: {e}"))?
            .ok_or_else(|| format!("Missing {path}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {path}: {e}"))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Package {path}: {e}"))?;
        Ok((bytes, package))
    }

    /// Compile a single-section particle mesh with independent base color and opacity roots.
    fn load(content: &Path, path: &str) -> Result<Self, String> {
        let mounts = FContentMounts::read(content).map_err(|e| format!("Particle mounts: {e}"))?;
        let (bytes, package) =
            Self::read(&mounts, path).map_err(|e| format!("Mesh source: {e}"))?;
        let (mesh, slots) = ue_engine::mesh::load_source_model(&bytes, &package)
            .map_err(|e| format!("Particle geometry: {e}"))?;
        let [slot] = slots.as_slice() else {
            return Err(format!(
                "Unsupported particle material count {}",
                slots.len()
            ));
        };
        let material = slot
            .interface
            .as_deref()
            .ok_or("Missing particle material")?;
        let (data, pkg) =
            Self::read(&mounts, material).map_err(|e| format!("Mesh material: {e}"))?;
        let resolve = |key: &str| {
            mounts
                .resolve(key)
                .map_err(|e| format!("Material input {key}: {e}"))
        };
        let color = FMaterialCompiler::vertex_colors(&data, &pkg, &[], &resolve)
            .map_err(|e| format!("Particle color {material}: {e}"))?;
        let mask = FMaterialCompiler::opacity_mask(&data, &pkg, &resolve)
            .map_err(|e| format!("Particle opacity {material}: {e}"))?;
        let texture = color
            .mesh_texture(mask.as_ref().map(|m| &m.0))
            .map_err(|e| format!("Bake {material}: {e}"))?;
        if mesh.triangles.is_empty() || mesh.triangles.len() != mesh.uv0.len() {
            return Err("Invalid particle UV stream".into());
        }
        let mut vertices = Vec::with_capacity(mesh.triangles.len() * 3);
        for (face, uv) in mesh.triangles.iter().zip(mesh.uv0) {
            for (&index, coord) in face.iter().zip(uv) {
                let position = *mesh.positions.get(index).ok_or("Bad mesh vertex index")?;
                vertices.push((position, coord));
            }
        }
        Ok(Self {
            vertices,
            clip: mask.map(|m| m.1),
            texture: Arc::new(FRHIMeshTexture {
                extent: texture.extent,
                levels: texture.mips,
            }),
        })
    }
}

#[derive(Default)]
pub struct FNiagaraRendererMeshes {
    data: BTreeMap<String, FMeshData>,
}

impl FNiagaraRendererMeshes {
    /// Compute particle mesh quaternion orientation across UE 6 facing modes and locked-axis space.
    #[allow(clippy::too_many_arguments)]
    pub fn calculate_mesh_orientation(
        facing_mode: mprops::ENiagaraMeshFacingMode,
        b_locked_axis_enable: bool,
        locked_axis: [f32; 3],
        locked_axis_space: mprops::ENiagaraMeshLockedAxisSpace,
        particle_pos: [f32; 3],
        particle_vel: [f32; 3],
        particle_rot: [f32; 4],
        view_origin: [f32; 3],
        view_forward: [f32; 3],
        local_to_world: &[[f32; 4]; 4],
    ) -> [f32; 4] {
        let base_facing_vec = match facing_mode {
            mprops::ENiagaraMeshFacingMode::Default => return quat_norm(particle_rot),
            mprops::ENiagaraMeshFacingMode::Velocity => norm_or(particle_vel, [1.0, 0.0, 0.0]),
            mprops::ENiagaraMeshFacingMode::CameraPosition => {
                norm_or(sub3(view_origin, particle_pos), [1.0, 0.0, 0.0])
            }
            mprops::ENiagaraMeshFacingMode::CameraPlane => {
                norm_or(scale3(view_forward, -1.0), [1.0, 0.0, 0.0])
            }
        };
        if b_locked_axis_enable {
            let world_axis = match locked_axis_space {
                mprops::ENiagaraMeshLockedAxisSpace::World => norm_or(locked_axis, [0.0, 0.0, 1.0]),
                mprops::ENiagaraMeshLockedAxisSpace::Simulation
                | mprops::ENiagaraMeshLockedAxisSpace::Local => {
                    let transformed = [
                        locked_axis[0] * local_to_world[0][0]
                            + locked_axis[1] * local_to_world[1][0]
                            + locked_axis[2] * local_to_world[2][0],
                        locked_axis[0] * local_to_world[0][1]
                            + locked_axis[1] * local_to_world[1][1]
                            + locked_axis[2] * local_to_world[2][1],
                        locked_axis[0] * local_to_world[0][2]
                            + locked_axis[1] * local_to_world[1][2]
                            + locked_axis[2] * local_to_world[2][2],
                    ];
                    norm_or(transformed, [0.0, 0.0, 1.0])
                }
            };
            let proj = dot3(base_facing_vec, world_axis);
            let planar = sub3(base_facing_vec, scale3(world_axis, proj));
            let forward = norm_or(planar, perpendicular_to(world_axis));
            return quat_from_xz(forward, world_axis);
        }
        quat_from_forward(base_facing_vec)
    }

    /// Sort and cull mesh particle instances using visibility tag and `mesh_source_index`.
    pub fn sort_and_cull_mesh_indices(
        props: &mprops::UNiagaraMeshRendererProperties,
        mesh_source_index: i32,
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
            renderer_visibility: props.renderer_visibility as i32,
            mesh_index: mesh_source_index,
            ..FNiagaraGPUSortInfo::default()
        };
        sort_info.set_sort_precision(props.sort_precision);

        let vf_vars = if matches!(
            props.sort_mode,
            ENiagaraSortMode::CustomAscending | ENiagaraSortMode::CustomDecending
        ) {
            props
                .renderer_layout_with_custom_sorting
                .get_vf_variables_rt()
        } else {
            props
                .renderer_layout_without_custom_sorting
                .get_vf_variables_rt()
        };
        if let Some(slot) = match props.sort_mode {
            ENiagaraSortMode::ViewDepth | ENiagaraSortMode::ViewDistance => {
                vf_vars.get(mprops::ENiagaraMeshVFLayout::POSITION)
            }
            ENiagaraSortMode::CustomAscending | ENiagaraSortMode::CustomDecending => {
                vf_vars.get(mprops::ENiagaraMeshVFLayout::CUSTOM_SORTING)
            }
            ENiagaraSortMode::None => None,
        } {
            sort_info.sort_attribute_offset = slot.get_encoded_dataset_offset();
        }
        for (i, var) in buffer.compiled_data.variables.iter().enumerate() {
            let Some(layout) = buffer.compiled_data.variable_layouts.get(i) else {
                continue;
            };
            if layout.get_num_int32_components() == 0 {
                continue;
            }
            if var.name == props.renderer_visibility_tag_binding.get_name() {
                sort_info.b_enable_culling = true;
                sort_info.renderer_vis_tag_attribute_offset =
                    layout.get_int32_component_start() as i32;
            } else if var.name == props.mesh_index_binding.get_name() {
                sort_info.b_enable_culling = true;
                sort_info.mesh_index_attribute_offset = layout.get_int32_component_start() as i32;
            }
        }
        if sort_info.sort_mode == ENiagaraSortMode::None && !sort_info.b_enable_culling {
            return (0..buffer.get_num_instances() as i32).collect();
        }
        if sort_info.sort_attribute_offset == -1 && !sort_info.b_enable_culling {
            return (0..buffer.get_num_instances() as i32).collect();
        }
        FNiagaraRenderer::sort_and_cull_indices(&sort_info, buffer, radix_sort_threshold)
    }

    /// Select LOD index clamped to optional bounds for one mesh entry.
    pub fn resolve_mesh_lod(
        mesh_props: &mprops::FNiagaraMeshRendererMeshProperties,
        computed_lod: i32,
        num_lods: i32,
    ) -> i32 {
        let max_lod = (num_lods - 1).max(0);
        let base = match mesh_props.lod_mode {
            mprops::ENiagaraMeshLODMode::LODLevel => mesh_props.lod_level,
            mprops::ENiagaraMeshLODMode::LODBias => computed_lod + mesh_props.lod_bias,
            mprops::ENiagaraMeshLODMode::ByComponentBounds
            | mprops::ENiagaraMeshLODMode::PerParticle => computed_lod,
        };
        let clamped = if mesh_props.b_use_lod_range {
            base.clamp(mesh_props.lod_range_min, mesh_props.lod_range_max)
        } else {
            base
        };
        clamped.clamp(0, max_lod)
    }

    /// Append camera-relative particles to the same reversed-Z stream as the player and level.
    pub fn append<'a>(
        &mut self,
        content: &Path,
        origin: [f32; 3],
        particles: impl Iterator<Item = FMeshParticle<'a>>,
        frame: &mut FRHIMeshBatch,
    ) -> Result<(), String> {
        let FRHIMeshBatch {
            vertices,
            indices,
            sections,
        } = frame;
        for particle in particles {
            if !self.data.contains_key(particle.mesh) {
                let mesh = FMeshData::load(content, particle.mesh)
                    .map_err(|e| format!("Mesh {}: {e}", particle.mesh))?;
                self.data.insert(particle.mesh.to_owned(), mesh);
            }
            let mesh = self
                .data
                .get(particle.mesh)
                .ok_or("Missing particle stream")?;
            let first =
                u32::try_from(indices.len()).map_err(|e| format!("Particle section start: {e}"))?;
            let count = mesh
                .vertices
                .len()
                .checked_mul(particle.count)
                .filter(|n| *n <= 1 << 22)
                .ok_or("Excessive particle geometry")?;
            let color = particle
                .color
                .map(|c| (c.clamp(0., 1.) * 255.).round() as u8);
            for _ in 0..particle.count {
                for &(point, uv) in &mesh.vertices {
                    let world = particle.transform.position(point.map(f64::from));
                    let position =
                        std::array::from_fn(|i| (world[i] - f64::from(origin[i])) as f32);
                    indices.push(
                        u32::try_from(vertices.len())
                            .map_err(|e| format!("Particle vertex: {e}"))?,
                    );
                    vertices.push(FSimpleElementVertex {
                        position,
                        uv,
                        color,
                        id: [0; 4],
                    });
                }
            }
            sections.push(FRHIMeshSection {
                particle: None,
                first,
                count: count as u32,
                texture: Some(mesh.texture.clone()),
                blend: mesh
                    .clip
                    .map_or(rhi::ERHIMeshBlend::Opaque, rhi::ERHIMeshBlend::Masked),
            });
        }
        Ok(())
    }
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

fn norm_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = dot3(v, v).sqrt();
    if len > 1.0e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        fallback
    }
}

fn perpendicular_to(axis: [f32; 3]) -> [f32; 3] {
    let seed = if axis[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    norm_or(cross3(seed, axis), [1.0, 0.0, 0.0])
}

fn quat_norm(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1.0e-6 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn quat_from_forward(forward: [f32; 3]) -> [f32; 4] {
    let x = norm_or(forward, [1.0, 0.0, 0.0]);
    let up_ref = if x[2].abs() > 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let y = norm_or(cross3(up_ref, x), [0.0, 1.0, 0.0]);
    let z = cross3(x, y);
    quat_from_xz(x, z)
}

fn quat_from_xz(x_in: [f32; 3], z_in: [f32; 3]) -> [f32; 4] {
    let x = norm_or(x_in, [1.0, 0.0, 0.0]);
    let y = norm_or(cross3(z_in, x), [0.0, 1.0, 0.0]);
    let z = cross3(x, y);
    let trace = x[0] + y[1] + z[2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (y[2] - z[1]) / s,
            (z[0] - x[2]) / s,
            (x[1] - y[0]) / s,
            0.25 * s,
        ]
    } else if x[0] > y[1] && x[0] > z[2] {
        let s = (1.0 + x[0] - y[1] - z[2]).sqrt() * 2.0;
        [
            0.25 * s,
            (x[1] + y[0]) / s,
            (z[0] + x[2]) / s,
            (y[2] - z[1]) / s,
        ]
    } else if y[1] > z[2] {
        let s = (1.0 + y[1] - x[0] - z[2]).sqrt() * 2.0;
        [
            (x[1] + y[0]) / s,
            0.25 * s,
            (y[2] + z[1]) / s,
            (z[0] - x[2]) / s,
        ]
    } else {
        let s = (1.0 + z[2] - x[0] - y[1]).sqrt() * 2.0;
        [
            (z[0] + x[2]) / s,
            (y[2] + z[1]) / s,
            0.25 * s,
            (x[1] - y[0]) / s,
        ]
    };
    quat_norm(q)
}
