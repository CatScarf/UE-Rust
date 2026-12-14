use crate::{bone_pose::FCSPose, skeletal_mesh_model::FSkeletalMeshModel};
use ue_core::transform::FTransform;

#[derive(Clone, Copy, Debug, Default)]
pub struct FFinalSkinVertex {
    pub position: [f32; 3],
    pub tangent_x: [f32; 3],
    pub tangent_z: [f32; 4],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Clone, Copy)]
struct FBoneInfluence {
    bone: usize,
    weight: f32,
}

struct FSourceVertex {
    position: [f32; 3],
    tangent: [f32; 3],
    normal: [f32; 3],
    end: usize,
}

#[derive(Default, Clone, Copy)]
struct FMatrix3x4([[f32; 4]; 3]);

impl FMatrix3x4 {
    /// Build an affine reference-to-current transform without dropping nonuniform scale.
    fn from_pose(reference: FTransform, current: FTransform) -> Self {
        let origin = current.position(reference.inverse_position([0.; 3]));
        let mut rows = [[0.; 4]; 3];
        for i in 0..3 {
            let mut axis = [0.; 3];
            axis[i] = 1.;
            let p = current.position(reference.inverse_position(axis));
            for j in 0..3 {
                rows[j][i] = (p[j] - origin[j]) as f32
            }
            rows[i][3] = origin[i] as f32;
        }
        Self(rows)
    }

    /// Blend the compact, nonzero influence span shared by position and tangent vectors.
    fn weighted(palette: &[Self], weights: &[FBoneInfluence]) -> Self {
        let mut out = Self::default();
        for influence in weights {
            let m = &palette[influence.bone];
            for (dst, src) in out.0.iter_mut().zip(&m.0) {
                for (x, &y) in dst.iter_mut().zip(src) {
                    *x += y * influence.weight
                }
            }
        }
        out
    }

    /// Apply a point with homogeneous coordinate one.
    fn position(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        self.0.map(|[a, b, c, d]| a * x + b * y + c * z + d)
    }

    /// Transform a direction with homogeneous coordinate zero and normalize its magnitude.
    fn direction(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let v = self.0.map(|[a, b, c, _]| a * x + b * y + c * z);
        let n = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
        if n <= f32::EPSILON {
            return [0.; 3];
        }
        let k = n.sqrt().recip();
        v.map(|x| x * k)
    }
}

pub struct FSkinnedMeshObjectCPUSkin {
    reference: Vec<FTransform>,
    palette: Vec<FMatrix3x4>,
    weights: Vec<FBoneInfluence>,
    source: Vec<FSourceVertex>,
    vertices: Vec<FFinalSkinVertex>,
}

impl FSkinnedMeshObjectCPUSkin {
    /// Resolve section-local influences once and preserve immutable UV, color and handedness.
    pub fn new(model: &FSkeletalMeshModel) -> Result<Self, String> {
        let mesh = &model.mesh.reference_skeleton;
        let reference = FCSPose::new(mesh).component()[..mesh.raw_count()].to_vec();
        if reference
            .iter()
            .any(|t| t.scale.iter().any(|s| s.abs() < 1.0e-8))
        {
            return Err("Singular mesh reference pose".into());
        }
        let lod = &model.lod0;
        let mut weights = Vec::with_capacity(lod.vertex_count * 4);
        let mut source = Vec::with_capacity(lod.vertex_count);
        let mut vertices = Vec::with_capacity(lod.vertex_count);
        for section in &lod.sections {
            for v in &section.vertices {
                let start = weights.len();
                for (&index, &weight) in v.influence_bones.iter().zip(&v.influence_weights) {
                    if weight == 0 {
                        continue;
                    }
                    let slot = usize::from(index);
                    let bone = usize::from(
                        *section
                            .bone_map
                            .get(slot)
                            .ok_or_else(|| format!("Unknown palette slot {slot}"))?,
                    );
                    if bone >= reference.len() {
                        return Err(format!("Invalid influence bone {bone}"));
                    }
                    weights.push(FBoneInfluence {
                        bone,
                        weight: f32::from(weight) / f32::from(u16::MAX),
                    });
                }
                if start == weights.len() {
                    return Err(format!("Unweighted vertex {}", vertices.len()));
                }
                let [x, y, z, _] = v.tangent_z;
                source.push(FSourceVertex {
                    position: v.position,
                    tangent: v.tangent_x,
                    normal: [x, y, z],
                    end: weights.len(),
                });
                vertices.push(FFinalSkinVertex {
                    position: v.position,
                    tangent_x: v.tangent_x,
                    tangent_z: v.tangent_z,
                    uv: v.uvs[0],
                    color: v.color,
                });
            }
        }
        let palette = vec![FMatrix3x4::default(); reference.len()];
        Ok(Self {
            reference,
            palette,
            weights,
            source,
            vertices,
        })
    }

    /// Expose indexed output in the imported model's original vertex order.
    pub fn vertices(&self) -> &[FFinalSkinVertex] {
        &self.vertices
    }

    /// Examine the normalized contribution of an individual mesh bone.
    pub fn bone_weight(&self, vertex: usize, bone: usize) -> Option<f32> {
        let end = self.source.get(vertex)?.end;
        let start = if vertex == 0 {
            0
        } else {
            self.source[vertex - 1].end
        };
        Some(
            self.weights[start..end]
                .iter()
                .filter(|v| v.bone == bone)
                .map(|v| v.weight)
                .sum(),
        )
    }

    /// Update the pose palette and skin an entire LOD without allocating per-frame scratch buffers.
    pub fn skin_vertices(
        &mut self,
        component: &[FTransform],
    ) -> Result<&[FFinalSkinVertex], String> {
        self.deform::<true>(component)
            .map_err(|e| format!("Full tangent skinning: {e}"))
    }

    /// Skip tangent X for the position and diffuse-normal stream used by owner visibility.
    pub fn skin_positions_and_normals(
        &mut self,
        component: &[FTransform],
    ) -> Result<&[FFinalSkinVertex], String> {
        self.deform::<false>(component)
            .map_err(|e| format!("Position and normal skinning: {e}"))
    }

    /// Share the weighted pose palette while specializing the requested vertex attributes.
    fn deform<const TANGENT: bool>(
        &mut self,
        component: &[FTransform],
    ) -> Result<&[FFinalSkinVertex], String> {
        if component.len() < self.reference.len() {
            return Err(format!(
                "Need {} component transforms, received {}",
                self.reference.len(),
                component.len()
            ));
        }
        for ((matrix, &bind), &current) in
            self.palette.iter_mut().zip(&self.reference).zip(component)
        {
            *matrix = FMatrix3x4::from_pose(bind, current)
        }
        let mut start = 0;
        for (v, out) in self.source.iter().zip(&mut self.vertices) {
            let span = &self.weights[start..v.end];
            let m = if let [one] = span {
                self.palette[one.bone]
            } else {
                FMatrix3x4::weighted(&self.palette, span)
            };
            out.position = m.position(v.position);
            if TANGENT {
                out.tangent_x = m.direction(v.tangent)
            }
            out.tangent_z[..3].copy_from_slice(&m.direction(v.normal));
            start = v.end;
        }
        Ok(&self.vertices)
    }
}
