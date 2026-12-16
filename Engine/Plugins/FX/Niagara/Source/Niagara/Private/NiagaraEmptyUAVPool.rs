use crate::niagara_data_interface_array_impl::ENDIArrayPixelFormat;
use crate::niagara_data_interface_volume_texture::ENiagaraTextureDimension;
use hashbrown::HashMap;

/// Empty UAV resource kind matching UE `ENiagaraEmptyUAVType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ENiagaraEmptyUAVType {
    Buffer = 0,
    Texture2D = 1,
    Texture2DArray = 2,
    Texture3D = 3,
    TextureCube = 4,
    TextureCubeArray = 5,
}

/// Allocated empty UAV handle tracked inside `FNiagaraEmptyUAVPool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FEmptyUavHandle {
    pub id: u64,
    pub format: ENDIArrayPixelFormat,
    pub uav_type: ENiagaraEmptyUAVType,
    pub overlap_begun: bool,
}

/// Per-format RHI UAV pool matching `FNiagaraEmptyUAVPool::FEmptyUAVPool`.
#[derive(Clone, Debug, Default)]
struct FEmptyUavSubPool {
    uavs: Vec<FEmptyUavHandle>,
    next_free_index: usize,
}

/// Per-format RDG buffer UAV pool matching `FBufferRDGUAVPool`.
#[derive(Clone, Debug, Default)]
struct FBufferRdgUavSubPool {
    uav_ids: Vec<u64>,
    next_free_index: usize,
}

/// Per-(format, dimension) RDG texture UAV pool matching `FTextureRDGUAVPool`.
#[derive(Clone, Debug, Default)]
struct FTextureRdgUavSubPool {
    uav_ids: Vec<u64>,
    next_free_index: usize,
}

/// Scoped RHI and RDG empty-UAV pool matching UE `FNiagaraEmptyUAVPool`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraEmptyUAVPool {
    uav_access_counter: u32,
    rdg_uav_access_counter: u32,
    next_handle_id: u64,
    uav_pools: HashMap<(ENiagaraEmptyUAVType, u8), FEmptyUavSubPool>,
    buffer_rdg_uav_pool: HashMap<u8, FBufferRdgUavSubPool>,
    texture_rdg_uav_pool: HashMap<(u8, u8), FTextureRdgUavSubPool>,
}

impl FNiagaraEmptyUAVPool {
    /// Construct an empty UAV pool.
    pub fn new() -> Self {
        Self::default()
    }

    /// Enter an RHI UAV pool access scope matching `FNiagaraEmptyUAVPoolScopedAccess` ctor.
    pub fn begin_uav_scope(&mut self) {
        self.uav_access_counter += 1;
    }

    /// Exit an RHI UAV pool access scope and reset free cursors when depth hits zero.
    pub fn end_uav_scope(&mut self) {
        self.uav_access_counter = self.uav_access_counter.saturating_sub(1);
        if self.uav_access_counter == 0 {
            self.reset_empty_uav_pools();
        }
    }

    /// Enter an RDG UAV pool access scope matching `FNiagaraEmptyRDGUAVPoolScopedAccess` ctor.
    pub fn begin_rdg_uav_scope(&mut self) {
        self.rdg_uav_access_counter += 1;
    }

    /// Exit an RDG UAV pool access scope and reset RDG cursors when depth hits zero.
    pub fn end_rdg_uav_scope(&mut self) {
        self.rdg_uav_access_counter = self.rdg_uav_access_counter.saturating_sub(1);
        if self.rdg_uav_access_counter == 0 {
            self.reset_empty_rdg_uav_pools();
        }
    }

    /// Clear transient per-frame RDG UAV pools matching `FNiagaraEmptyUAVPool::Tick`.
    pub fn tick(&mut self) {
        self.buffer_rdg_uav_pool.clear();
        self.texture_rdg_uav_pool.clear();
    }

    /// Allocate or reuse an empty RHI UAV matching `GetEmptyUAVFromPool`.
    pub fn get_empty_uav_from_pool(
        &mut self,
        format: ENDIArrayPixelFormat,
        uav_type: ENiagaraEmptyUAVType,
    ) -> Result<FEmptyUavHandle, String> {
        if self.uav_access_counter == 0 {
            return Err("Accessing EmptyUAVPool outside a scoped access".to_string());
        }
        let key = (uav_type, format_key(format));
        let next_id = &mut self.next_handle_id;
        let pool = self.uav_pools.entry(key).or_default();
        if pool.next_free_index == pool.uavs.len() {
            *next_id += 1;
            pool.uavs.push(FEmptyUavHandle {
                id: *next_id,
                format,
                uav_type,
                overlap_begun: true,
            });
        }
        let handle = pool.uavs[pool.next_free_index];
        pool.next_free_index += 1;
        Ok(handle)
    }

    /// Allocate or reuse a transient RDG buffer UAV matching `GetEmptyRDGUAVFromPool(Format)`.
    pub fn get_empty_rdg_buffer_uav(
        &mut self,
        format: ENDIArrayPixelFormat,
    ) -> Result<u64, String> {
        if self.rdg_uav_access_counter == 0 {
            return Err("Accessing RDG EmptyUAVPool outside a scoped access".to_string());
        }
        let next_id = &mut self.next_handle_id;
        let pool = self
            .buffer_rdg_uav_pool
            .entry(format_key(format))
            .or_default();
        if pool.next_free_index == pool.uav_ids.len() {
            *next_id += 1;
            pool.uav_ids.push(*next_id);
        }
        let id = pool.uav_ids[pool.next_free_index];
        pool.next_free_index += 1;
        Ok(id)
    }

    /// Allocate or reuse a transient RDG texture UAV matching `GetEmptyRDGUAVFromPool(Format, Dimension)`.
    pub fn get_empty_rdg_texture_uav(
        &mut self,
        format: ENDIArrayPixelFormat,
        dimension: ENiagaraTextureDimension,
    ) -> Result<u64, String> {
        if self.rdg_uav_access_counter == 0 {
            return Err("Accessing RDG EmptyUAVPool outside a scoped access".to_string());
        }
        let key = (format_key(format), dimension_key(dimension));
        let next_id = &mut self.next_handle_id;
        let pool = self.texture_rdg_uav_pool.entry(key).or_default();
        if pool.next_free_index == pool.uav_ids.len() {
            *next_id += 1;
            pool.uav_ids.push(*next_id);
        }
        let id = pool.uav_ids[pool.next_free_index];
        pool.next_free_index += 1;
        Ok(id)
    }

    /// Reset all RHI sub-pool cursors to zero matching `ResetEmptyUAVPools`.
    pub fn reset_empty_uav_pools(&mut self) {
        for pool in self.uav_pools.values_mut() {
            pool.next_free_index = 0;
        }
    }

    /// Reset all RDG sub-pool cursors to zero matching `ResetEmptyRDGUAVPools`.
    pub fn reset_empty_rdg_uav_pools(&mut self) {
        for pool in self.buffer_rdg_uav_pool.values_mut() {
            pool.next_free_index = 0;
        }
        for pool in self.texture_rdg_uav_pool.values_mut() {
            pool.next_free_index = 0;
        }
    }

    /// Return total allocated RHI empty UAV count matching `STAT_NiagaraEmptyUAVPool`.
    pub fn total_allocated_rhi_uavs(&self) -> usize {
        self.uav_pools.values().map(|p| p.uavs.len()).sum()
    }
}

/// Convert `ENDIArrayPixelFormat` to a compact map key.
fn format_key(format: ENDIArrayPixelFormat) -> u8 {
    match format {
        ENDIArrayPixelFormat::G32R32F => 0,
        ENDIArrayPixelFormat::A32B32G32R32F => 1,
        ENDIArrayPixelFormat::R32Sint => 2,
        ENDIArrayPixelFormat::R8Uint => 3,
        ENDIArrayPixelFormat::R32Float => 4,
    }
}

/// Convert `ENiagaraTextureDimension` to a compact map key.
fn dimension_key(dim: ENiagaraTextureDimension) -> u8 {
    match dim {
        ENiagaraTextureDimension::Texture2D => 0,
        ENiagaraTextureDimension::Texture2DArray => 1,
        ENiagaraTextureDimension::Texture3D => 2,
        ENiagaraTextureDimension::TextureCube => 3,
    }
}
