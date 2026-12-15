use super::first_person::FMask;
use rhi::{FRHIMeshSection, FSimpleElementVertex as Vertex};

type Point = [f32; 3];

struct FProjectedVertex {
    position: Point,
    code: u8,
    keep: bool,
    output: u32,
}

pub(super) struct FViewFrustum {
    x: Point,
    y: Point,
    w: Point,
    near: f32,
}

impl FViewFrustum {
    /// Extract the homogeneous planes of the actual reversed-Z owner draw.
    pub fn new(projection: [[f32; 4]; 4]) -> Self {
        let column = |i: usize| [projection[0][i], projection[1][i], projection[2][i]];
        Self {
            x: column(0),
            y: column(1),
            w: column(3),
            near: projection[3][2],
        }
    }

    /// Reject only common outside half-spaces, leaving crossing edges to hardware clipping.
    fn code(&self, position: Point) -> u8 {
        let x = super::dot(position, self.x);
        let y = super::dot(position, self.y);
        let w = super::dot(position, self.w);
        let margin = 8. * f32::EPSILON * (x.abs() + y.abs() + w.abs() + self.near);
        let extent = w + margin;
        u8::from(x < -extent)
            | (u8::from(x > extent) << 1)
            | (u8::from(y < -extent) << 2)
            | (u8::from(y > extent) << 3)
            | (u8::from(extent < self.near) << 4)
    }
}

#[derive(Default)]
pub(super) struct FSectionVisibility {
    projected: Vec<FProjectedVertex>,
}

pub(super) use rhi::FRHIMeshBatch as FVisibleMesh;

impl FSectionVisibility {
    /// Cache clip codes and spatial opacity once per section vertex.
    pub fn project(
        &mut self,
        positions: impl Iterator<Item = Point>,
        frustum: &FViewFrustum,
        mask: &FMask<'_>,
    ) {
        self.projected.clear();
        let masked = mask.program.masked();
        self.projected
            .extend(positions.map(|position| FProjectedVertex {
                position,
                code: frustum.code(position),
                keep: !masked || mask.visible(position),
                output: u32::MAX,
            }));
    }

    /// Shade each surviving vertex at most once, including hidden ends of partially clipped edges.
    fn emit(
        &mut self,
        source: usize,
        mesh: &mut FVisibleMesh,
        shade: &impl Fn(usize, Point) -> Vertex,
    ) -> Result<u32, String> {
        let v = &mut self.projected[source];
        if v.output == u32::MAX {
            v.output = u32::try_from(mesh.vertices.len())
                .map_err(|e| format!("Visible vertex index: {e}"))?;
            mesh.vertices.push(shade(source, v.position))
        }
        Ok(v.output)
    }

    /// Remap surviving indexed triangles without merging sections or changing winding.
    pub fn gather(
        &mut self,
        section: &super::FSection,
        mask: &FMask<'_>,
        mesh: &mut FVisibleMesh,
        shade: impl Fn(usize, Point) -> Vertex,
    ) -> Result<(), String> {
        let start = mesh.indices.len();
        for &[a, b, c] in &section.triangles {
            let tri = [a as usize, b as usize, c as usize];
            let [x, y, z] = tri.map(|i| &self.projected[i]);
            if x.code & y.code & z.code != 0 || !(x.keep || y.keep || z.keep) {
                continue;
            }
            let keep = [x.keep, y.keep, z.keep];
            let mut ids = [0; 3];
            for (out, i) in ids.iter_mut().zip(tri) {
                *out = self
                    .emit(i, mesh, &shade)
                    .map_err(|e| format!("Compact owner section: {e}"))?;
            }
            if keep == [true; 3] {
                mesh.indices.extend_from_slice(&ids)
            } else {
                mask.boundary(ids, keep, &mut mesh.vertices, &mut mesh.indices)
                    .map_err(|e| format!("Cut owner section: {e}"))?;
            }
        }
        if start < mesh.indices.len() {
            mesh.sections.push(FRHIMeshSection {
                particle: None,
                blend: rhi::ERHIMeshBlend::Opaque,
                first: u32::try_from(start).map_err(|e| format!("Visible section offset: {e}"))?,
                count: u32::try_from(mesh.indices.len() - start)
                    .map_err(|e| format!("Visible section count: {e}"))?,
                texture: section.texture.clone(),
            })
        }
        Ok(())
    }
}

impl crate::scene_view_state::FPreviousViewInfo {
    /// Test roll, pitch and yaw independently before checking the squared camera displacement.
    pub fn is_large_camera_movement(
        &self,
        view: &ue_engine::FSceneView,
        rotation_degrees: f32,
        translation_cm: f32,
    ) -> bool {
        let limit = rotation_degrees.to_radians().cos();
        for (current, previous) in view.view_axes().into_iter().zip(self.axes) {
            let cosine =
                current[0] * previous[0] + current[1] * previous[1] + current[2] * previous[2];
            if (cosine as f32) < limit {
                return true;
            }
        }
        let [x, y, z] = std::array::from_fn(|i| f64::from(view.origin[i]) - self.origin[i]);
        x * x + y * y + z * z > f64::from(translation_cm * translation_cm)
    }

    /// Resolve the shared transform reset predicate before exposure and temporal reconstruction.
    pub fn reset_camera(mut self, view: &ue_engine::FSceneView, real_time: f32) -> bool {
        if view.origin_offset_this_frame != [0.; 3] {
            self.apply_world_offset(view.origin_offset_this_frame);
        }
        let delta = real_time - self.last_render_time;
        delta < -0.0001
            || self.last_render_time < 0.0001
            || view.camera_cut
            || self.is_large_camera_movement(view, 75., view.camera_cut_translation_threshold)
            || view.force_camera_visibility_reset
    }
}

impl crate::scene_view_state::FSceneViewState {
    /// Keep previous transforms available until a replacement frame has reached the renderer.
    pub fn prev_transforms_reset(&self, view: &ue_engine::FSceneView, real_time: f32) -> bool {
        self.prev_frame_view_info
            .is_none_or(|state| state.reset_camera(view, real_time))
    }
}
