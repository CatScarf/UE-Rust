use crate::niagara_constants::{PARAMETER_COLLECTION_NAMESPACE_STRING, USER_NAMESPACE_STRING};

/// Large World Coordinates converter between double world space and float simulation space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraLWCConverter {
    pub system_world_pos: [f64; 3],
}

impl FNiagaraLWCConverter {
    /// Construct a converter anchored at `system_world_pos`.
    pub const fn new(system_world_pos: [f64; 3]) -> Self {
        Self { system_world_pos }
    }

    /// Convert a double-precision world position into float32 simulation space.
    pub fn convert_world_to_simulation_position(&self, world_pos: [f64; 3]) -> [f32; 3] {
        [
            (world_pos[0] - self.system_world_pos[0]) as f32,
            (world_pos[1] - self.system_world_pos[1]) as f32,
            (world_pos[2] - self.system_world_pos[2]) as f32,
        ]
    }

    /// Convert a float32 simulation position back to double-precision world space.
    pub fn convert_simulation_position_to_world(&self, sim_pos: [f32; 3]) -> [f64; 3] {
        [
            f64::from(sim_pos[0]) + self.system_world_pos[0],
            f64::from(sim_pos[1]) + self.system_world_pos[1],
            f64::from(sim_pos[2]) + self.system_world_pos[2],
        ]
    }

    /// Shift a row-major 4x4 world matrix into simulation space by subtracting `system_world_pos`.
    pub fn convert_world_to_simulation_matrix(&self, mut m: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
        m[3][0] -= self.system_world_pos[0];
        m[3][1] -= self.system_world_pos[1];
        m[3][2] -= self.system_world_pos[2];
        m
    }

    /// Shift a row-major 4x4 simulation matrix into world space by adding `system_world_pos`.
    pub fn convert_simulation_to_world_matrix(&self, mut m: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
        m[3][0] += self.system_world_pos[0];
        m[3][1] += self.system_world_pos[1];
        m[3][2] += self.system_world_pos[2];
        m
    }
}

/// Struct field conversion mode between LWC double storage and simulation float storage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraStructConversionType {
    #[default]
    CopyOnly,
    DoubleToFloat,
    Vector2,
    Vector3,
    Vector4,
    Quat,
}

/// Byte-level field conversion descriptor matching UE `FNiagaraStructConversionStep`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraStructConversionStep {
    pub lwc_bytes: usize,
    pub lwc_offset: usize,
    pub simulation_bytes: usize,
    pub simulation_offset: usize,
    pub conversion_type: ENiagaraStructConversionType,
}

impl FNiagaraStructConversionStep {
    /// Copy `count` elements from LWC double byte storage into float32 simulation byte storage.
    pub fn copy_to_sim(
        &self,
        lwc_data: &[u8],
        sim_data: &mut [u8],
        count: usize,
        lwc_stride: usize,
        sim_stride: usize,
    ) -> bool {
        let components = match self.conversion_type {
            ENiagaraStructConversionType::CopyOnly => {
                if self.lwc_bytes != self.simulation_bytes {
                    return false;
                }
                for i in 0..count {
                    let s0 = i * lwc_stride + self.lwc_offset;
                    let d0 = i * sim_stride + self.simulation_offset;
                    let (Some(src), Some(dst)) = (
                        lwc_data.get(s0..s0 + self.lwc_bytes),
                        sim_data.get_mut(d0..d0 + self.simulation_bytes),
                    ) else {
                        return false;
                    };
                    dst.copy_from_slice(src);
                }
                return true;
            }
            ENiagaraStructConversionType::DoubleToFloat => 1usize,
            ENiagaraStructConversionType::Vector2 => 2usize,
            ENiagaraStructConversionType::Vector3 => 3usize,
            ENiagaraStructConversionType::Vector4 | ENiagaraStructConversionType::Quat => 4usize,
        };
        if self.lwc_bytes != components * 8 || self.simulation_bytes != components * 4 {
            return false;
        }
        for i in 0..count {
            let s_base = i * lwc_stride + self.lwc_offset;
            let d_base = i * sim_stride + self.simulation_offset;
            for c in 0..components {
                let s0 = s_base + c * 8;
                let d0 = d_base + c * 4;
                let (Some(sb), Some(db)) = (lwc_data.get(s0..s0 + 8), sim_data.get_mut(d0..d0 + 4))
                else {
                    return false;
                };
                let Ok(arr) = <[u8; 8]>::try_from(sb) else {
                    return false;
                };
                let val = f64::from_le_bytes(arr) as f32;
                db.copy_from_slice(&val.to_le_bytes());
            }
        }
        true
    }

    /// Copy `count` elements from float32 simulation byte storage back to LWC double storage.
    pub fn copy_from_sim(
        &self,
        sim_data: &[u8],
        lwc_data: &mut [u8],
        count: usize,
        sim_stride: usize,
        lwc_stride: usize,
    ) -> bool {
        let components = match self.conversion_type {
            ENiagaraStructConversionType::CopyOnly => {
                if self.lwc_bytes != self.simulation_bytes {
                    return false;
                }
                for i in 0..count {
                    let s0 = i * sim_stride + self.simulation_offset;
                    let d0 = i * lwc_stride + self.lwc_offset;
                    let (Some(src), Some(dst)) = (
                        sim_data.get(s0..s0 + self.simulation_bytes),
                        lwc_data.get_mut(d0..d0 + self.lwc_bytes),
                    ) else {
                        return false;
                    };
                    dst.copy_from_slice(src);
                }
                return true;
            }
            ENiagaraStructConversionType::DoubleToFloat => 1usize,
            ENiagaraStructConversionType::Vector2 => 2usize,
            ENiagaraStructConversionType::Vector3 => 3usize,
            ENiagaraStructConversionType::Vector4 | ENiagaraStructConversionType::Quat => 4usize,
        };
        if self.lwc_bytes != components * 8 || self.simulation_bytes != components * 4 {
            return false;
        }
        for i in 0..count {
            let s_base = i * sim_stride + self.simulation_offset;
            let d_base = i * lwc_stride + self.lwc_offset;
            for c in 0..components {
                let s0 = s_base + c * 4;
                let d0 = d_base + c * 8;
                let (Some(sb), Some(db)) = (sim_data.get(s0..s0 + 4), lwc_data.get_mut(d0..d0 + 8))
                else {
                    return false;
                };
                let Ok(arr) = <[u8; 4]>::try_from(sb) else {
                    return false;
                };
                let val = f64::from(f32::from_le_bytes(arr));
                db.copy_from_slice(&val.to_le_bytes());
            }
        }
        true
    }
}

/// Format `"<namespace>.<variable_name>"` matching `FNiagaraVariableBase::SetNamespacedName`.
pub fn set_namespaced_name(namespace: &str, variable_name: &str) -> String {
    format!("{namespace}.{variable_name}")
}

/// Strip `expected_namespace.` prefix from `name` when present, returning the stripped string.
pub fn remove_root_namespace(name: &str, expected_namespace: &str) -> Option<String> {
    let rest = name.strip_prefix(expected_namespace)?.strip_prefix('.')?;
    (!rest.is_empty()).then(|| rest.to_string())
}

/// Replace `expected_namespace.` prefix with `new_namespace.` when present.
pub fn replace_root_namespace(
    name: &str,
    expected_namespace: &str,
    new_namespace: &str,
) -> Option<String> {
    let rest = remove_root_namespace(name, expected_namespace)?;
    Some(format!("{new_namespace}.{rest}"))
}

/// Return true when `name` resides in `User.` or `NPC.` external namespaces.
pub fn is_in_external_namespace(name: &str) -> bool {
    remove_root_namespace(name, USER_NAMESPACE_STRING).is_some()
        || remove_root_namespace(name, PARAMETER_COLLECTION_NAMESPACE_STRING).is_some()
}

/// Compute a deterministic 128-bit version GUID from an object path string.
pub fn create_stable_version_guid(object_path: &str) -> u128 {
    if object_path.is_empty() {
        return 0;
    }
    let mut lo: u64 = 0xcbf2_9ce4_8422_2325;
    let mut hi: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in object_path.as_bytes() {
        lo ^= u64::from(b);
        lo = lo.wrapping_mul(0x0000_0100_0000_01b3);
        hi ^= u64::from(b.rotate_left(3));
        hi = hi.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (u128::from(hi) << 64) | u128::from(lo)
}
