use crate::niagara_data_channel_handler::UNiagaraDataChannelHandler;
use crate::niagara_simulation_task_priority::ENiagaraTickingGroup;

/// Resource access intent passed to `UNiagaraDataChannelHandler_Global::FindData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDataChannelAccessType {
    #[default]
    Read,
    Write,
}

/// Global single-instance channel storage managed by `UNiagaraDataChannelHandler_Global`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGlobalChannelDataState {
    pub begin_frame_calls: u32,
    pub end_frame_calls: u32,
    pub consumed_tick_groups: Vec<ENiagaraTickingGroup>,
}

/// Global Niagara Data Channel definition matching UE `UNiagaraDataChannel_Global`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataChannelGlobal {
    pub channel_id: u64,
    pub channel_name: String,
    pub keep_previous_frame_data: bool,
}

impl UNiagaraDataChannelGlobal {
    /// Instantiate and initialize a global handler (`UNiagaraDataChannel_Global::CreateHandler`).
    pub fn create_handler(&self) -> UNiagaraDataChannelHandlerGlobal {
        let mut handler = UNiagaraDataChannelHandlerGlobal::default();
        handler.init(self.channel_id, &self.channel_name);
        handler
    }
}

/// Single global data-channel handler matching UE `UNiagaraDataChannelHandler_Global`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataChannelHandlerGlobal {
    pub base: UNiagaraDataChannelHandler,
    pub data: Option<FNiagaraGlobalChannelDataState>,
    pub dump_handler_tick: bool,
}

impl UNiagaraDataChannelHandlerGlobal {
    /// Initialize base handler for `(channel_id, channel_name)` (`Init`).
    pub fn init(&mut self, channel_id: u64, channel_name: &str) {
        self.base.init(channel_id, channel_name, 1);
    }

    /// Release global channel data and clean up base handler (`Cleanup`).
    pub fn cleanup(&mut self) {
        self.data = None;
        self.base.cleanup();
    }

    /// Propagate frame start to base handler and allocated data (`BeginFrame`).
    pub fn begin_frame(&mut self, delta_time: f32) {
        self.base.begin_frame(delta_time);
        if let Some(d) = self.data.as_mut() {
            d.begin_frame_calls += 1;
        }
    }

    /// Propagate frame end to allocated data (`EndFrame`).
    pub fn end_frame(&mut self, _delta_time: f32) {
        if let Some(d) = self.data.as_mut() {
            d.end_frame_calls += 1;
        }
    }

    /// Tick handler and consume publish requests for `tick_group` (`Tick`).
    pub fn tick(&mut self, delta_seconds: f32, tick_group: ENiagaraTickingGroup) {
        self.base.tick(delta_seconds, tick_group);
        if let Some(d) = self.data.as_mut() {
            d.consumed_tick_groups.push(tick_group);
        }
    }

    /// Lazily create and return the single global data instance (`FindData`).
    pub fn find_data(
        &mut self,
        _access_type: ENiagaraDataChannelAccessType,
    ) -> &mut FNiagaraGlobalChannelDataState {
        self.data
            .get_or_insert_with(FNiagaraGlobalChannelDataState::default)
    }
}
