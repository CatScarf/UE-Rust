use super::{
    FProcMeshSection, FProcMeshVertex, UKismetProceduralMeshLibrary, UProceduralMeshComponent,
};
use ue_core::transform::{FTransform, FVector};

#[path = "ProceduralMeshCap.rs"]
mod cap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EProcMeshSliceCapOption {
    NoCap,
    CreateNewSectionForCap,
    UseLastSectionForCap,
}

pub struct FProcMeshSlice {
    pub other_half: Option<UProceduralMeshComponent>,
    pub other_material_indices: Vec<Option<usize>>,
    pub cap_section: Option<usize>,
}

struct FSlicePlane {
    origin: FVector,
    normal: FVector,
}

/// Measure the signed projection onto a unit direction.
fn dot(a: FVector, b: FVector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Normalize a finite direction without accepting a collapsed cutting plane.
fn unit(v: FVector) -> Result<FVector, String> {
    let len = dot(v, v).sqrt();
    if !len.is_finite() || len < 1e-8 {
        return Err("Invalid slice plane direction".into());
    }
    Ok(v.map(|x| x / len))
}

impl FSlicePlane {
    /// Transform a world-space plane into component space, including nonuniform scale.
    fn local(pose: FTransform, point: FVector, direction: FVector) -> Result<Self, String> {
        let origin = pose.inverse_position(point);
        if !origin.iter().all(|x| x.is_finite()) {
            return Err("Nonfinite slice origin".into());
        }
        let axis = pose.rotation.inverse().rotate(direction);
        let normal = unit(std::array::from_fn(|i| axis[i] * pose.scale[i]))
            .map_err(|e| format!("Local cutting plane: {e}"))?;
        Ok(Self { origin, normal })
    }

    /// Evaluate a point relative to the plane before projecting to preserve local precision.
    fn distance(&self, p: FVector) -> f64 {
        dot(std::array::from_fn(|i| p[i] - self.origin[i]), self.normal)
    }

    /// Classify the section bounds using the two extremal support points.
    fn side(&self, [lo, hi]: [FVector; 2]) -> std::cmp::Ordering {
        let min = std::array::from_fn(|i| if self.normal[i] >= 0. { lo[i] } else { hi[i] });
        let max = std::array::from_fn(|i| if self.normal[i] >= 0. { hi[i] } else { lo[i] });
        if self.distance(min) > 0. {
            std::cmp::Ordering::Greater
        } else if self.distance(max) < 0. {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }
}

impl FProcMeshVertex {
    /// Interpolate the native cut-edge attributes while preserving tangent handedness.
    fn intersection(self, other: Self, alpha: f64) -> Self {
        let lerp = |a: f64, b: f64| a + (b - a) * alpha;
        let mut v = Self::default();
        for i in 0..3 {
            v.position[i] = lerp(self.position[i], other.position[i]);
            v.normal[i] = lerp(self.normal[i], other.normal[i]);
            v.tangent.tangent_x[i] = lerp(self.tangent.tangent_x[i], other.tangent.tangent_x[i]);
        }
        v.tangent.flip_tangent_y = self.tangent.flip_tangent_y;
        v.uv[0] = std::array::from_fn(|i| lerp(self.uv[0][i], other.uv[0][i]));
        v.color = std::array::from_fn(|i| lerp(self.color[i].into(), other.color[i].into()) as u8);
        v
    }
}

#[derive(Default)]
struct FClipPolygon {
    vertices: [usize; 4],
    len: usize,
}

impl FClipPolygon {
    /// Append one corner in the source triangle's traversal order.
    fn push(&mut self, index: usize) {
        self.vertices[self.len] = index;
        self.len += 1;
    }

    /// Triangulate the clipped triangle or quad without changing winding.
    fn emit(self, section: &mut FProcMeshSection) {
        for i in 2..self.len {
            section
                .triangles
                .push([self.vertices[0], self.vertices[i - 1], self.vertices[i]]);
        }
    }
}

struct FSectionClip<'a> {
    source: &'a FProcMeshSection,
    distances: Vec<f64>,
    remap: Vec<usize>,
    halves: [FProcMeshSection; 2],
    other: bool,
}

impl<'a> FSectionClip<'a> {
    /// Copy original vertices once and index their destination by the sign of the distance.
    fn new(source: &'a FProcMeshSection, plane: &FSlicePlane, other: bool) -> Self {
        let mut halves = [FProcMeshSection::default(), FProcMeshSection::default()];
        let mut distances = Vec::with_capacity(source.vertices.len());
        let mut remap = Vec::with_capacity(source.vertices.len());
        for v in &source.vertices {
            let distance = plane.distance(v.position);
            let side = usize::from(distance <= 0.);
            let target = &mut halves[side].vertices;
            remap.push(target.len());
            distances.push(distance);
            if side == 0 || other {
                target.push(*v)
            }
        }
        Self {
            source,
            distances,
            remap,
            halves,
            other,
        }
    }

    /// Emit both sides of a split triangle and record the intersection for cap generation.
    fn triangle(&mut self, face: [usize; 3], edges: &mut Vec<[FVector; 2]>) {
        let mut polygons = [FClipPolygon::default(), FClipPolygon::default()];
        let mut first = None;
        for i in 0..3 {
            let a = face[i];
            let b = face[(i + 1) % 3];
            let da = self.distances[a];
            let db = self.distances[b];
            let side = usize::from(da <= 0.);
            polygons[side].push(self.remap[a]);
            if (da > 0.) == (db > 0.) {
                continue;
            }
            let v = self.source.vertices[a]
                .intersection(self.source.vertices[b], (da / (da - db)).clamp(0., 1.));
            for (polygon, section) in polygons
                .iter_mut()
                .zip(&mut self.halves)
                .take(1 + usize::from(self.other))
            {
                polygon.push(section.vertices.len());
                section.vertices.push(v);
            }
            if let Some(p) = first.replace(v.position)
                && p != v.position
            {
                edges.push([p, v.position])
            }
        }
        for (polygon, section) in polygons
            .into_iter()
            .zip(&mut self.halves)
            .take(1 + usize::from(self.other))
        {
            polygon.emit(section);
        }
    }

    /// Refit only the surviving halves and clear slots that no longer own triangles.
    fn split(mut self, edges: &mut Vec<[FVector; 2]>) -> [FProcMeshSection; 2] {
        for &face in &self.source.triangles {
            self.triangle(face, edges)
        }
        for half in &mut self.halves {
            if half.triangles.is_empty() {
                *half = Default::default()
            } else {
                half.refit()
            }
        }
        self.halves
    }
}

impl UKismetProceduralMeshLibrary {
    /// Split a component while preserving the original section slots and compacting the detached side.
    pub fn slice_procedural_mesh(
        mesh: &mut UProceduralMeshComponent,
        pose: FTransform,
        point: FVector,
        normal: FVector,
        create_other_half: bool,
        option: EProcMeshSliceCapOption,
    ) -> Result<FProcMeshSlice, String> {
        let plane =
            FSlicePlane::local(pose, point, normal).map_err(|e| format!("Slice transform: {e}"))?;
        let mut edges = Vec::new();
        let mut result = FProcMeshSlice {
            other_half: None,
            other_material_indices: Vec::new(),
            cap_section: None,
        };
        let mut other = UProceduralMeshComponent {
            use_complex_as_simple: mesh.use_complex_as_simple,
            ..Default::default()
        };
        for (slot, section) in mesh.sections.iter_mut().enumerate() {
            let Some(bounds) = section.bounds else {
                continue;
            };
            if section.triangles.is_empty() {
                continue;
            }
            let detached = match plane.side(bounds) {
                std::cmp::Ordering::Greater => continue,
                std::cmp::Ordering::Less => std::mem::take(section),
                std::cmp::Ordering::Equal => {
                    let [kept, removed] =
                        FSectionClip::new(section, &plane, create_other_half).split(&mut edges);
                    *section = kept;
                    removed
                }
            };
            if create_other_half && !detached.triangles.is_empty() {
                other.sections.push(detached);
                result.other_material_indices.push(Some(slot));
            }
        }
        if option != EProcMeshSliceCapOption::NoCap && !edges.is_empty() {
            let cap = cap::build(&plane, edges);
            if !cap.triangles.is_empty() {
                let new = option == EProcMeshSliceCapOption::CreateNewSectionForCap;
                result.cap_section = Some(mesh.append_cap(&cap, new, false));
                if !other.sections.is_empty() {
                    other.append_cap(&cap, new, true);
                    if new {
                        result.other_material_indices.push(None)
                    }
                }
            }
        }
        if !other.sections.is_empty() {
            result.other_half = Some(other)
        }
        Ok(result)
    }
}

impl UProceduralMeshComponent {
    /// Attach the planar faces to a new or existing section and invert the opposite surface.
    fn append_cap(&mut self, cap: &FProcMeshSection, new: bool, reverse: bool) -> usize {
        if new || self.sections.is_empty() {
            self.sections.push(Default::default())
        }
        let slot = self.sections.len() - 1;
        let target = &mut self.sections[slot];
        let start = target.vertices.len();
        target
            .vertices
            .extend(cap.vertices.iter().copied().map(|mut vertex| {
                if reverse {
                    vertex.normal = vertex.normal.map(|x| -x);
                    vertex.tangent.tangent_x = vertex.tangent.tangent_x.map(|x| -x);
                }
                vertex
            }));
        target.triangles.extend(cap.triangles.iter().map(|face| {
            let mut indices = face.map(|index| start + index);
            if reverse {
                indices.swap(1, 2)
            }
            indices
        }));
        target.refit();
        slot
    }
}
