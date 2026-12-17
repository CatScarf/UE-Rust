use super::{FSceneView, mesh_draw_commands::FMeshDrawCommandBuilder};
use crate::{FRenderTimings, mesh_pass::FMeshPassProcessor};
use std::sync::Arc;
use ue_engine::particle_system::FMeshParticle;

pub(super) struct FMeshParticleCollector<'a> {
    pub origin: [f32; 3],
    pub view: &'a FSceneView,
    pub vertices: &'a mut FMeshDrawCommandBuilder,
    pub sections: &'a mut Vec<rhi::FRHIGBufferSection>,
    pub processor: &'a mut FMeshPassProcessor,
    pub timings: &'a mut FRenderTimings,
}

impl FMeshParticleCollector<'_> {
    /// Preserve original particle order for equal-depth translucent sections.
    pub fn submit(&mut self, particles: &[FMeshParticle], base: u32) -> Result<(), String> {
        for (index, particle) in particles.iter().enumerate() {
            let primitive = u32::try_from(index + 1)
                .ok()
                .and_then(|n| base.checked_add(n))
                .ok_or("Particle primitive id overflow")?;
            self.append(particle, primitive)
                .map_err(|e| format!("Particle {} {}: {e}", particle.system, particle.mesh))?
        }
        Ok(())
    }

    /// Reuse the compiled shader and texture table while replacing only particle uniforms.
    fn append(&mut self, p: &FMeshParticle, primitive: u32) -> Result<(), String> {
        let program = &p.render_data.program;
        let shader = self
            .processor
            .material(program, rhi::EGBufferChannel::Deferred)
            .map_err(|e| format!("Mesh particle shader: {e}"))?
            .ok_or("Missing mounted particle shader")?;
        let template = shader
            .pixel_shader
            .as_ref()
            .ok_or("Particle material requires a translated shader")?;
        if template.attachment != 4
            || template.tangent_space
            || template.object_bounds
            || template.extra_uv[0] != 0
        {
            return Err(format!("Unsupported particle surface {}", p.material));
        }
        let uniforms = program
            .particle_uniforms(p.color)
            .map_err(|e| format!("Particle data: {e}"))?;
        let pixel_shader = Arc::new(rhi::FRHIMaterialShader {
            attachment: template.attachment,
            vertex_color: template.vertex_color,
            extra_uv: template.extra_uv,
            object_bounds: template.object_bounds,
            tangent_space: template.tangent_space,
            resources: template.resources.clone(),
            code: template.code.clone(),
            uniforms,
            ..Default::default()
        });
        let mesh = &p.render_data.mesh;
        self.vertices
            .reserve(mesh.triangles.len())
            .map_err(|e| format!("Reserve mesh particle: {e}"))?;
        let start = self.vertices.len();
        for (index, tri) in mesh.triangles.iter().enumerate() {
            let face = tri.map(|vertex| {
                p.pose
                    .position(mesh.positions[vertex].map(f64::from))
                    .map(|x| x as f32)
            });
            let Some(flat) = super::geometric_normal(face) else {
                continue;
            };
            for (corner, world) in face.into_iter().enumerate() {
                let coordinates = shader
                    .coordinates(Some(mesh.uv0[index][corner]))
                    .ok_or("Missing particle UV coordinate")?;
                self.vertices.push(rhi::FGBufferVertex {
                    primitive,
                    coordinates,
                    position: std::array::from_fn(|i| world[i] - self.origin[i]),
                    normal: flat,
                    properties: [
                        shader.inputs.metallic,
                        shader.inputs.specular,
                        shader.inputs.roughness,
                        1. / 255.,
                    ],
                    base_color: shader.inputs.base_color,
                    vertex_color: [255; 4],
                    extra_uv: [0.; 4],
                });
            }
        }
        let command = self.vertices.command(start, false);
        let (first, count) = command.range();
        if count == 0 {
            return Ok(());
        }
        let distance = p
            .pose
            .translation
            .iter()
            .zip(self.view.origin)
            .map(|(x, y)| (*x as f32 - y).powi(2))
            .sum();
        self.timings.particle_triangles += count as usize / 3;
        self.timings.translucent_triangles += count as usize / 3;
        self.sections.push(rhi::FRHIGBufferSection {
            primitive: 0,
            receives_decals: false,
            card_shader: None,
            card_ranges: Vec::new(),
            nanite: false,
            shadow_depth: None,
            selection_depth: None,
            custom_depth: None,
            translucent_distance: Some(distance),
            first,
            count,
            vertex_bounds: None,
            pixel_shader: Some(pixel_shader),
            textures: shader.textures,
            spans: vec![rhi::FRHIMeshDrawSpan {
                indices: first..first + count,
                cull_mode: rhi::ERasterizerCullMode::None,
                facing: rhi::ECardMaterialFacing::Single,
            }],
        });
        Ok(())
    }
}
