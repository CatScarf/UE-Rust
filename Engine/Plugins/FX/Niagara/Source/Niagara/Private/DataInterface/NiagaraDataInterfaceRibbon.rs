use crate::ribbons::FNiagaraRibbonShapePoint;
use hashbrown::HashMap;

/// VM function name for position-only ribbon shape setup matching `SetRibbonShapeName`.
pub const SET_RIBBON_SHAPE_NAME: &str = "SetRibbonShape";
/// VM function name for full point/normal/V ribbon shape setup matching `SetRibbonShapeFullName`.
pub const SET_RIBBON_SHAPE_FULL_NAME: &str = "SetRibbonShapeFull";

const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

/// Runtime ribbon cross-section shape matching `FNiagaraRibbonShape`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonShape {
    pub points: Vec<FNiagaraRibbonShapePoint>,
    pub closed_shape: bool,
    pub use_material_backface_culling: bool,
    pub enable_accurate_geometry: bool,
}

impl FNiagaraRibbonShape {
    /// Return true when shape has enough points to define at least one edge.
    pub fn is_valid(&self) -> bool {
        if self.closed_shape {
            self.points.len() >= 3
        } else {
            self.points.len() >= 2
        }
    }
}

/// Per-system-instance ribbon shape state matching `NDIRibbonLocal::FInstanceData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIRibbonInstanceData {
    pub shape: FNiagaraRibbonShape,
    pub version: u32,
}

/// Derive vertex normals and arc-length-normalized `texture_v` matching `NDIRibbonLocal::ComputeAutoNormalsAndV`.
pub fn compute_auto_normals_and_v(shape: &mut FNiagaraRibbonShape) {
    if !shape.is_valid() {
        return;
    }
    let num_points = shape.points.len();
    let num_edges = if shape.closed_shape {
        num_points
    } else {
        num_points - 1
    };

    let mut total_length = 0.0f32;
    for i in 0..num_edges {
        let a = i;
        let b = (i + 1) % num_points;
        let dx = shape.points[b].position[0] - shape.points[a].position[0];
        let dy = shape.points[b].position[1] - shape.points[a].position[1];
        let len = (dx * dx + dy * dy).sqrt();
        shape.points[i].texture_v = total_length;
        total_length += len;
    }
    if !shape.closed_shape {
        shape.points[num_points - 1].texture_v = total_length;
    }

    let positions: Vec<[f32; 2]> = shape.points.iter().map(|p| p.position).collect();
    for i in 0..num_points {
        let mut nx = 0.0f32;
        let mut ny = 0.0f32;
        if shape.closed_shape || i > 0 {
            let prev = (i + num_points - 1) % num_points;
            let ex = positions[i][0] - positions[prev][0];
            let ey = positions[i][1] - positions[prev][1];
            nx += -ey;
            ny += ex;
        }
        if shape.closed_shape || i + 1 < num_points {
            let next = (i + 1) % num_points;
            let ex = positions[next][0] - positions[i][0];
            let ey = positions[next][1] - positions[i][1];
            nx += -ey;
            ny += ex;
        }
        let len = (nx * nx + ny * ny).sqrt();
        shape.points[i].normal = if len > KINDA_SMALL_NUMBER {
            [nx / len, ny / len]
        } else {
            [0.0, 1.0]
        };
        shape.points[i].texture_v = if total_length > KINDA_SMALL_NUMBER {
            shape.points[i].texture_v / total_length
        } else {
            0.0
        };
    }
}

/// CPU-only ribbon shape data interface matching UE `UNiagaraDataInterfaceRibbon`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceRibbon {
    pub ribbon_shape_closed: bool,
    pub ribbon_use_material_backface_culling: bool,
    pub ribbon_enable_accurate_geometry: bool,
    pub instances: HashMap<u64, FNDIRibbonInstanceData>,
}

impl UNiagaraDataInterfaceRibbon {
    /// Initialize per-instance ribbon shape flags matching `InitPerInstanceData`.
    pub fn init_per_instance_data(&mut self, system_instance_id: u64) -> bool {
        self.instances.insert(
            system_instance_id,
            FNDIRibbonInstanceData {
                shape: FNiagaraRibbonShape {
                    points: Vec::new(),
                    closed_shape: self.ribbon_shape_closed,
                    use_material_backface_culling: self.ribbon_use_material_backface_culling,
                    enable_accurate_geometry: self.ribbon_enable_accurate_geometry,
                },
                version: 0,
            },
        );
        true
    }

    /// Destroy per-instance state matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.instances.remove(&system_instance_id);
    }

    /// Compare two ribbon DIs matching `Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.ribbon_shape_closed == other.ribbon_shape_closed
            && self.ribbon_use_material_backface_culling
                == other.ribbon_use_material_backface_culling
            && self.ribbon_enable_accurate_geometry == other.ribbon_enable_accurate_geometry
    }

    /// Copy settings into `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.ribbon_shape_closed = self.ribbon_shape_closed;
        destination.ribbon_use_material_backface_culling =
            self.ribbon_use_material_backface_culling;
        destination.ribbon_enable_accurate_geometry = self.ribbon_enable_accurate_geometry;
        true
    }

    /// Validate variadic input types for `SetRibbonShape` / `SetRibbonShapeFull` matching `GetVMExternalFunction`.
    pub fn validate_variadic_binding(function_name: &str, variadic_input_types: &[&str]) -> bool {
        match function_name {
            SET_RIBBON_SHAPE_NAME => variadic_input_types.iter().all(|&ty| ty == "Vec2"),
            SET_RIBBON_SHAPE_FULL_NAME => variadic_input_types
                .iter()
                .all(|&ty| ty == "NiagaraRibbonShapePoint"),
            _ => false,
        }
    }

    /// Set shape positions and compute auto normals + V matching `VMSetRibbonShape`.
    pub fn vm_set_ribbon_shape(
        &mut self,
        system_instance_id: u64,
        execute: bool,
        positions: &[[f32; 2]],
    ) {
        if !execute {
            return;
        }
        if let Some(inst) = self.instances.get_mut(&system_instance_id) {
            inst.shape.points = positions
                .iter()
                .map(|&position| FNiagaraRibbonShapePoint {
                    position,
                    normal: [0.0, 1.0],
                    texture_v: 0.0,
                })
                .collect();
            compute_auto_normals_and_v(&mut inst.shape);
            inst.version = inst.version.wrapping_add(1);
        }
    }

    /// Set full custom ribbon shape points matching `VMSetRibbonShapeFull`.
    pub fn vm_set_ribbon_shape_full(
        &mut self,
        system_instance_id: u64,
        execute: bool,
        points: &[FNiagaraRibbonShapePoint],
    ) {
        if !execute {
            return;
        }
        if let Some(inst) = self.instances.get_mut(&system_instance_id) {
            inst.shape.points = points.to_vec();
            inst.version = inst.version.wrapping_add(1);
        }
    }

    /// Return the ribbon shape only when valid and newer than `in_out_version` matching `GetRibbonShape`.
    pub fn get_ribbon_shape(
        &self,
        system_instance_id: u64,
        in_out_version: &mut u32,
    ) -> Option<FNiagaraRibbonShape> {
        let inst = self.instances.get(&system_instance_id)?;
        if !inst.shape.is_valid() || inst.version == *in_out_version {
            return None;
        }
        *in_out_version = inst.version;
        Some(inst.shape.clone())
    }
}
