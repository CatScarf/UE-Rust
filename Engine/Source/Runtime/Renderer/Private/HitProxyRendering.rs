use super::{FSceneRenderer, FSceneView, UWorld};
use rhi::{FRHIHitProxyPass, FSimpleElementVertex};
use ue_engine::mesh::FPositionVertexBuffer;

#[derive(Default)]
pub(super) struct FHitProxyMesh {
    pub(super) vertices: Vec<FSimpleElementVertex>,
    pub(super) indices: Vec<u32>,
}

impl FHitProxyMesh {
    /// Reuse identical source corners within one component while preserving the actor ID.
    pub(super) fn append(
        &mut self,
        stream: &FPositionVertexBuffer,
        origin: [f32; 3],
        actor: usize,
        color: [u8; 4],
    ) -> Result<(), String> {
        if actor >= 0xffffff {
            return Err("Hit proxy index exceeds RGB capacity".into());
        }
        let [b, g, r, _] = (actor as u32 + 1).to_le_bytes();
        let id = [r, g, b, 255];
        let base =
            u32::try_from(self.vertices.len()).map_err(|e| format!("Mesh batch offset: {e}"))?;
        if stream.positions.len() > (u32::MAX - base) as usize {
            return Err("Indexed draw exceeds 32-bit vertex range".into());
        }
        self.vertices
            .extend(stream.positions.iter().map(|point| FSimpleElementVertex {
                position: std::array::from_fn(|i| point[i] - origin[i]),
                uv: [0.5; 2],
                id,
                color,
            }));
        self.indices
            .extend(stream.indices.iter().map(|&v| base + v));
        Ok(())
    }

    /// Use the same analytic boxes as the scene's non-mesh ray intersection path.
    pub(super) fn box_faces(center: [f32; 3], size: [f32; 3]) -> [ue_engine::mesh::Triangle; 12] {
        let corners: [[f32; 3]; 8] = std::array::from_fn(|i| {
            std::array::from_fn(|axis| {
                center[axis] + if i & (1 << axis) == 0 { -0.5 } else { 0.5 } * size[axis]
            })
        });
        [
            [0, 1, 3],
            [0, 3, 2],
            [4, 6, 7],
            [4, 7, 5],
            [0, 4, 5],
            [0, 5, 1],
            [2, 3, 7],
            [2, 7, 6],
            [0, 2, 6],
            [0, 6, 4],
            [1, 5, 7],
            [1, 7, 3],
        ]
        .map(|face| face.map(|i| corners[i]))
    }

    /// Project into the subrectangle with an infinite reversed-Z perspective matrix.
    pub(super) fn projection(
        view: &FSceneView,
        [left, top, right, bottom]: [i32; 4],
    ) -> [[f32; 4]; 4] {
        let sx = 2. / f64::from(right - left);
        let sy = 2. / f64::from(bottom - top);
        let dx = f64::from(view.center[0] - left as f32) * sx - 1.;
        let dy = 1. - f64::from(view.center[1] - top as f32) * sy;
        let [right, up, forward] = view.view_axes();
        let [x, y] = view.projection_scale();
        let x = x * f64::from(view.rect.width()) * sx * 0.5;
        let y = y * f64::from(view.rect.height()) * sy * 0.5;
        let mut m = [[0.; 4]; 4];
        for (i, row) in m.iter_mut().enumerate().take(3) {
            if view.parallel {
                row[0] = (right[i] * f64::from(view.focal) * sx) as f32;
                row[1] = (up[i] * f64::from(view.focal_y()) * sy) as f32;
            } else {
                row[0] = (right[i] * x + dx * forward[i]) as f32;
                row[1] = (up[i] * y + dy * forward[i]) as f32;
                row[3] = forward[i] as f32;
            }
        }
        if view.parallel {
            m[3] = [dx as f32, dy as f32, 0.5, 1.];
        } else {
            m[3][2] = view.near_clip_plane;
        }
        m
    }

    /// Decode BGRA readback in stable actor order, reserving zero for the background.
    fn actors(bytes: &[u8], count: usize) -> Result<Vec<usize>, String> {
        let mut selected = vec![false; count];
        for &[b, g, r, _] in bytes.as_chunks::<4>().0 {
            let index = u32::from_le_bytes([b, g, r, 0]) as usize;
            if index != 0 {
                *selected
                    .get_mut(index - 1)
                    .ok_or_else(|| format!("Invalid selection id {index}"))? = true;
            }
        }
        Ok(selected
            .into_iter()
            .enumerate()
            .filter_map(|(i, hit)| hit.then_some(i))
            .collect())
    }
}

impl FSceneRenderer {
    /// Return only actors contributing visible pixels inside a perspective selection box.
    pub fn actors_in_hit_proxy(
        &mut self,
        view: &FSceneView,
        world: &UWorld,
        rect: [i32; 4],
    ) -> Result<Vec<usize>, String> {
        if view.parallel || !self.backend.supports_hit_proxies() {
            return Err("Perspective hit proxy rendering unavailable".into());
        }
        let left = rect[0].max(view.rect.min.x);
        let top = rect[1].max(view.rect.min.y);
        let right = rect[2].min(view.rect.max.x);
        let bottom = rect[3].min(view.rect.max.y);
        if right <= left || bottom <= top {
            return Ok(Vec::new());
        }
        let extent = [(right - left) as u32, (bottom - top) as u32];
        let mut mesh = FHitProxyMesh::default();
        for (i, actor) in world.actors.iter().enumerate() {
            if !actor.visible || view.hidden(world, i) {
                continue;
            }
            let bounds;
            let faces = if let Some(scene) = &world.geometry {
                let Some(Some(component)) = scene.components.get(i) else {
                    continue;
                };
                component
                    .position_buffer()
                    .map_err(|e| format!("Index hit proxy {i}: {e}"))?
            } else {
                bounds = FPositionVertexBuffer::from_triangles(&FHitProxyMesh::box_faces(
                    actor.location,
                    actor.size,
                ))
                .map_err(|e| format!("Index box proxy {i}: {e}"))?;
                &bounds
            };
            mesh.append(faces, view.origin, i, [255; 4])
                .map_err(|e| format!("Batch actor {i}: {e}"))?;
        }
        if mesh.indices.is_empty() {
            return Ok(Vec::new());
        }
        let pass = FRHIHitProxyPass {
            extent,
            transform: FHitProxyMesh::projection(view, [left, top, right, bottom]),
            vertices: &mesh.vertices,
            indices: &mesh.indices,
        };
        let pixels = self
            .backend
            .hit_proxies(&pass)
            .map_err(|e| format!("Render hit proxies: {e}"))?
            .ok_or("Hit proxy pipeline missing")?;
        if pixels.len() != extent[0] as usize * extent[1] as usize * 4 {
            return Err("Unexpected hit proxy readback size".into());
        }
        FHitProxyMesh::actors(&pixels, world.actors.len())
            .map_err(|e| format!("Resolve visible actors: {e}"))
    }
}
