use crossbeam_queue::SegQueue;

/// Exported per-particle record matching UE `FBasicParticleData`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FBasicParticleData {
    pub position: [f64; 3],
    pub size: f32,
    pub velocity: [f64; 3],
}

/// Callback receiver trait matching UE `INiagaraParticleCallbackHandler`.
pub trait INiagaraParticleCallbackHandler {
    /// Receive all particle records exported during the completed simulation tick.
    fn receive_particle_data(
        &mut self,
        data: &[FBasicParticleData],
        system_name: &str,
        simulation_position_offset: [f64; 3],
    );
}

/// GPU readback element budget policy matching UE `ENDIExport_GPUAllocationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDIExportGPUAllocationMode {
    #[default]
    FixedSize,
    PerParticle,
}

/// Per-instance thread-safe export queue (`FNDIExportInstanceData`).
#[derive(Default)]
pub struct FNDIExportInstanceData {
    gathered_data: SegQueue<FBasicParticleData>,
    pub simulation_position_offset: [f64; 3],
    pub max_elements_per_frame: usize,
    written_this_frame: usize,
}

impl FNDIExportInstanceData {
    /// Construct an export instance buffer with an element cap (`0` = unlimited).
    pub fn new(max_elements_per_frame: usize) -> Self {
        Self {
            gathered_data: SegQueue::new(),
            simulation_position_offset: [0.0; 3],
            max_elements_per_frame,
            written_this_frame: 0,
        }
    }

    /// Conditionally enqueue a particle record into the lock-free export queue (`ExportData`).
    pub fn export_data(&mut self, b_condition: bool, record: FBasicParticleData) -> bool {
        if !b_condition {
            return false;
        }
        if self.max_elements_per_frame > 0 && self.written_this_frame >= self.max_elements_per_frame
        {
            return false;
        }
        self.gathered_data.push(record);
        self.written_this_frame += 1;
        true
    }

    /// Drain all exported records and invoke `handler` only when at least one record exists.
    pub fn flush_post_simulate(
        &mut self,
        system_name: &str,
        handler: &mut dyn INiagaraParticleCallbackHandler,
    ) -> usize {
        let mut batch = Vec::with_capacity(self.written_this_frame);
        while let Some(item) = self.gathered_data.pop() {
            batch.push(item);
        }
        self.written_this_frame = 0;
        let count = batch.len();
        if count > 0 {
            handler.receive_particle_data(&batch, system_name, self.simulation_position_offset);
        }
        count
    }
}

/// Particle-data export data interface matching UE `UNiagaraDataInterfaceExport`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceExport {
    pub callback_handler_parameter_name: String,
    pub gpu_allocation_mode: ENDIExportGPUAllocationMode,
    pub gpu_allocation_fixed_size: i32,
    pub gpu_allocation_per_particle_size: f32,
}

impl Default for UNiagaraDataInterfaceExport {
    /// Construct an export DI matching UE default GPU budget (`FixedSize = 64`).
    fn default() -> Self {
        Self {
            callback_handler_parameter_name: String::new(),
            gpu_allocation_mode: ENDIExportGPUAllocationMode::FixedSize,
            gpu_allocation_fixed_size: 64,
            gpu_allocation_per_particle_size: 1.0,
        }
    }
}

impl UNiagaraDataInterfaceExport {
    /// Compute reserved GPU readback element count clamped by `max_gpu_readback_count`.
    pub fn compute_gpu_allocation_count(
        &self,
        emitter_particle_count: u32,
        max_gpu_readback_count: u32,
    ) -> u32 {
        let raw = match self.gpu_allocation_mode {
            ENDIExportGPUAllocationMode::FixedSize => self.gpu_allocation_fixed_size.max(0) as u32,
            ENDIExportGPUAllocationMode::PerParticle => ((emitter_particle_count as f32)
                * self.gpu_allocation_per_particle_size.max(0.0))
            .ceil() as u32,
        };
        raw.min(max_gpu_readback_count)
    }
}
