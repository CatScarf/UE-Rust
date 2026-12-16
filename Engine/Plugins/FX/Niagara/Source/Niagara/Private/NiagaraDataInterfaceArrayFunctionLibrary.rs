use crate::niagara_constants::USER_NAMESPACE_STRING;
use crate::niagara_types::FNiagaraLWCConverter;
use hashbrown::HashMap;

/// Typed Niagara array payload covering all `UNiagaraDataInterfaceArray*` variants.
#[derive(Clone, Debug, PartialEq)]
pub enum FNiagaraArrayVariant {
    Float(Vec<f32>),
    Float2(Vec<[f32; 2]>),
    Float3(Vec<[f32; 3]>),
    Position(Vec<[f32; 3]>),
    Float4(Vec<[f32; 4]>),
    Color(Vec<[f32; 4]>),
    Quat(Vec<[f32; 4]>),
    Matrix(Vec<[[f32; 4]; 4]>),
    Int32(Vec<i32>),
    UInt8(Vec<u8>),
    Bool(Vec<bool>),
    NiagaraID(Vec<(i32, i32)>),
}

/// Owner target for array writes matching `FNDIArrayParameterOwner`.
#[derive(Clone, Debug, Default)]
pub struct FNDIArrayParameterOwner {
    pub asset_name: String,
    pub system_world_pos: [f64; 3],
    pub parameters: HashMap<String, FNiagaraArrayVariant>,
}

impl FNDIArrayParameterOwner {
    /// Construct an array parameter owner anchored at LWC tile origin `system_world_pos`.
    pub fn new(asset_name: impl Into<String>, system_world_pos: [f64; 3]) -> Self {
        Self {
            asset_name: asset_name.into(),
            system_world_pos,
            parameters: HashMap::new(),
        }
    }

    /// Register a typed array parameter slot using automatic `User.` prefix normalization.
    pub fn register_array(&mut self, override_name: &str, initial: FNiagaraArrayVariant) {
        self.parameters
            .insert(normalize_user_param(override_name), initial);
    }

    /// Return the LWC converter for this owner matching `GetLWCConverter`.
    pub fn lwc_converter(&self) -> FNiagaraLWCConverter {
        FNiagaraLWCConverter::new(self.system_world_pos)
    }

    /// Borrow a registered array parameter by name.
    pub fn get_param(&self, override_name: &str) -> Option<&FNiagaraArrayVariant> {
        self.parameters.get(&normalize_user_param(override_name))
    }

    /// Mutably borrow a registered array parameter by name.
    pub fn get_param_mut(&mut self, override_name: &str) -> Option<&mut FNiagaraArrayVariant> {
        self.parameters
            .get_mut(&normalize_user_param(override_name))
    }
}

/// Normalize an override parameter name to ensure it begins with `User.`.
fn normalize_user_param(override_name: &str) -> String {
    let prefix = format!("{USER_NAMESPACE_STRING}.");
    if override_name.starts_with(&prefix) {
        override_name.to_string()
    } else {
        format!("{prefix}{override_name}")
    }
}

/// Write a single value into `vec` at `index`, optionally resizing with `default_val` when `b_size_to_fit` is true.
fn set_vec_element<T: Clone>(
    vec: &mut Vec<T>,
    index: i32,
    value: T,
    default_val: T,
    b_size_to_fit: bool,
) -> bool {
    if index < 0 {
        return false;
    }
    let idx = index as usize;
    if idx >= vec.len() {
        if !b_size_to_fit {
            return false;
        }
        vec.resize(idx + 1, default_val);
    }
    vec[idx] = value;
    true
}

/// Convert a double-precision 4x4 matrix to float32 precision.
fn matrix_f64_to_f32(m: [[f64; 4]; 4]) -> [[f32; 4]; 4] {
    [
        [
            m[0][0] as f32,
            m[0][1] as f32,
            m[0][2] as f32,
            m[0][3] as f32,
        ],
        [
            m[1][0] as f32,
            m[1][1] as f32,
            m[1][2] as f32,
            m[1][3] as f32,
        ],
        [
            m[2][0] as f32,
            m[2][1] as f32,
            m[2][2] as f32,
            m[2][3] as f32,
        ],
        [
            m[3][0] as f32,
            m[3][1] as f32,
            m[3][2] as f32,
            m[3][3] as f32,
        ],
    ]
}

/// Convert a float32 4x4 matrix to double precision.
fn matrix_f32_to_f64(m: [[f32; 4]; 4]) -> [[f64; 4]; 4] {
    [
        [
            f64::from(m[0][0]),
            f64::from(m[0][1]),
            f64::from(m[0][2]),
            f64::from(m[0][3]),
        ],
        [
            f64::from(m[1][0]),
            f64::from(m[1][1]),
            f64::from(m[1][2]),
            f64::from(m[1][3]),
        ],
        [
            f64::from(m[2][0]),
            f64::from(m[2][1]),
            f64::from(m[2][2]),
            f64::from(m[2][3]),
        ],
        [
            f64::from(m[3][0]),
            f64::from(m[3][1]),
            f64::from(m[3][2]),
            f64::from(m[3][3]),
        ],
    ]
}

/// Identity 4x4 float32 matrix.
fn identity_matrix_f32() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Identity 4x4 double matrix.
fn identity_matrix_f64() -> [[f64; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Blueprint and C++ array access library matching `UNiagaraDataInterfaceArrayFunctionLibrary`.
pub struct UNiagaraDataInterfaceArrayFunctionLibrary;

impl UNiagaraDataInterfaceArrayFunctionLibrary {
    /// Set float array data matching `SetNiagaraArrayFloat`.
    pub fn set_niagara_array_float(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[f32],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Float(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set float array data from double slices matching the C++ `TConstArrayView<double>` overload.
    pub fn set_niagara_array_float_f64(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[f64],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Float(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend(data.iter().map(|&v| v as f32));
            return true;
        }
        false
    }

    /// Set 2D vector array data matching `SetNiagaraArrayVector2D`.
    pub fn set_niagara_array_vector2d(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[[f32; 2]],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Float2(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set 3D vector array data matching `SetNiagaraArrayVector`.
    pub fn set_niagara_array_vector(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[[f32; 3]],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Float3(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set LWC world-space position array data, rebasing to simulation space matching `SetNiagaraArrayPosition`.
    pub fn set_niagara_array_position(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        world_positions: &[[f64; 3]],
    ) -> bool {
        let converter = target.lwc_converter();
        if let Some(FNiagaraArrayVariant::Position(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend(
                world_positions
                    .iter()
                    .map(|&p| converter.convert_world_to_simulation_position(p)),
            );
            return true;
        }
        false
    }

    /// Set 4D vector array data matching `SetNiagaraArrayVector4`.
    pub fn set_niagara_array_vector4(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[[f32; 4]],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Float4(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set linear color array data matching `SetNiagaraArrayColor`.
    pub fn set_niagara_array_color(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[[f32; 4]],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Color(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set quaternion array data matching `SetNiagaraArrayQuat`.
    pub fn set_niagara_array_quat(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[[f32; 4]],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Quat(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set 4x4 matrix array data with optional LWC rebasing matching `SetNiagaraArrayMatrix`.
    pub fn set_niagara_array_matrix(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[[[f64; 4]; 4]],
        b_apply_lwc_rebase: bool,
    ) -> bool {
        let converter = target.lwc_converter();
        if let Some(FNiagaraArrayVariant::Matrix(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend(data.iter().map(|&m| {
                let rebased = if b_apply_lwc_rebase {
                    converter.convert_world_to_simulation_matrix(m)
                } else {
                    m
                };
                matrix_f64_to_f32(rebased)
            }));
            return true;
        }
        false
    }

    /// Set int32 array data matching `SetNiagaraArrayInt32`.
    pub fn set_niagara_array_int32(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[i32],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Int32(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Set int32 array data from `i64` slices matching the C++ `TConstArrayView<int64>` overload.
    pub fn set_niagara_array_int32_i64(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[i64],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Int32(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend(data.iter().map(|&v| v as i32));
            return true;
        }
        false
    }

    /// Set uint8 array data from int32 slice matching `SetNiagaraArrayUInt8`.
    pub fn set_niagara_array_uint8(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[i32],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::UInt8(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend(data.iter().map(|&v| v as u8));
            return true;
        }
        false
    }

    /// Set bool array data matching `SetNiagaraArrayBool`.
    pub fn set_niagara_array_bool(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        data: &[bool],
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Bool(dst)) = target.get_param_mut(override_name) {
            dst.clear();
            dst.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Copy float array data matching `GetNiagaraArrayFloat`.
    pub fn get_niagara_array_float(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
    ) -> Vec<f32> {
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::Float(v)) => v.clone(),
            _ => Vec::new(),
        }
    }

    /// Copy LWC world-space position array data matching `GetNiagaraArrayPosition`.
    pub fn get_niagara_array_position(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
    ) -> Vec<[f64; 3]> {
        let converter = target.lwc_converter();
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::Position(v)) => v
                .iter()
                .map(|&p| converter.convert_simulation_position_to_world(p))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Copy 4x4 matrix array data with optional LWC rebasing matching `GetNiagaraArrayMatrix`.
    pub fn get_niagara_array_matrix(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
        b_apply_lwc_rebase: bool,
    ) -> Vec<[[f64; 4]; 4]> {
        let converter = target.lwc_converter();
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::Matrix(v)) => v
                .iter()
                .map(|&m| {
                    let mat = matrix_f32_to_f64(m);
                    if b_apply_lwc_rebase {
                        converter.convert_simulation_to_world_matrix(mat)
                    } else {
                        mat
                    }
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Copy int32 array data matching `GetNiagaraArrayInt32`.
    pub fn get_niagara_array_int32(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
    ) -> Vec<i32> {
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::Int32(v)) => v.clone(),
            _ => Vec::new(),
        }
    }

    /// Copy uint8 array data widened to `i32` matching `GetNiagaraArrayUInt8`.
    pub fn get_niagara_array_uint8(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
    ) -> Vec<i32> {
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::UInt8(v)) => v.iter().map(|&b| i32::from(b)).collect(),
            _ => Vec::new(),
        }
    }

    /// Copy bool array data matching `GetNiagaraArrayBool`.
    pub fn get_niagara_array_bool(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
    ) -> Vec<bool> {
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::Bool(v)) => v.clone(),
            _ => Vec::new(),
        }
    }

    /// Set a single float element matching `SetNiagaraArrayFloatValue`.
    pub fn set_niagara_array_float_value(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        index: i32,
        value: f32,
        b_size_to_fit: bool,
    ) -> bool {
        if let Some(FNiagaraArrayVariant::Float(dst)) = target.get_param_mut(override_name) {
            return set_vec_element(dst, index, value, 0.0, b_size_to_fit);
        }
        false
    }

    /// Set a single LWC world-space position element matching `SetNiagaraArrayPositionValue`.
    pub fn set_niagara_array_position_value(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        index: i32,
        world_pos: [f64; 3],
        b_size_to_fit: bool,
    ) -> bool {
        let sim_pos = target
            .lwc_converter()
            .convert_world_to_simulation_position(world_pos);
        if let Some(FNiagaraArrayVariant::Position(dst)) = target.get_param_mut(override_name) {
            return set_vec_element(dst, index, sim_pos, [0.0; 3], b_size_to_fit);
        }
        false
    }

    /// Set a single 4x4 matrix element with optional LWC rebasing matching `SetNiagaraArrayMatrixValue`.
    pub fn set_niagara_array_matrix_value(
        target: &mut FNDIArrayParameterOwner,
        override_name: &str,
        index: i32,
        value: [[f64; 4]; 4],
        b_size_to_fit: bool,
        b_apply_lwc_rebase: bool,
    ) -> bool {
        let mat = if b_apply_lwc_rebase {
            target
                .lwc_converter()
                .convert_world_to_simulation_matrix(value)
        } else {
            value
        };
        if let Some(FNiagaraArrayVariant::Matrix(dst)) = target.get_param_mut(override_name) {
            return set_vec_element(
                dst,
                index,
                matrix_f64_to_f32(mat),
                identity_matrix_f32(),
                b_size_to_fit,
            );
        }
        false
    }

    /// Get a single float element matching `GetNiagaraArrayFloatValue`.
    pub fn get_niagara_array_float_value(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
        index: i32,
    ) -> f32 {
        if index < 0 {
            return 0.0;
        }
        match target.get_param(override_name) {
            Some(FNiagaraArrayVariant::Float(v)) => v.get(index as usize).copied().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    /// Get a single world-space position element matching `GetNiagaraArrayPositionValue`.
    pub fn get_niagara_array_position_value(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
        index: i32,
    ) -> [f64; 3] {
        let sim = if index < 0 {
            [0.0; 3]
        } else {
            match target.get_param(override_name) {
                Some(FNiagaraArrayVariant::Position(v)) => {
                    v.get(index as usize).copied().unwrap_or([0.0; 3])
                }
                _ => [0.0; 3],
            }
        };
        target
            .lwc_converter()
            .convert_simulation_position_to_world(sim)
    }

    /// Get a single 4x4 matrix element with optional LWC rebasing matching `GetNiagaraArrayMatrixValue`.
    pub fn get_niagara_array_matrix_value(
        target: &FNDIArrayParameterOwner,
        override_name: &str,
        index: i32,
        b_apply_lwc_rebase: bool,
    ) -> [[f64; 4]; 4] {
        let sim = if index < 0 {
            identity_matrix_f64()
        } else {
            match target.get_param(override_name) {
                Some(FNiagaraArrayVariant::Matrix(v)) => v
                    .get(index as usize)
                    .copied()
                    .map(matrix_f32_to_f64)
                    .unwrap_or_else(identity_matrix_f64),
                _ => identity_matrix_f64(),
            }
        };
        if b_apply_lwc_rebase {
            target
                .lwc_converter()
                .convert_simulation_to_world_matrix(sim)
        } else {
            sim
        }
    }
}
