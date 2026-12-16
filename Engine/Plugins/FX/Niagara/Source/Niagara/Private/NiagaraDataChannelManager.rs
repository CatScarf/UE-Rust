use std::sync::Arc;

use hashbrown::HashMap;

use crate::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelHandlerGlobal, FNiagaraDataChannelId,
    INiagaraDataChannelHandler, UNiagaraDataChannel,
};

/// Receiver component handle queued for deferred restart after a tick group finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FNiagaraReceiverId(pub u64);

/// World-level manager owning runtime Niagara Data Channel handlers and receiver restarts.
pub struct FNiagaraDataChannelManager {
    channels: HashMap<FNiagaraDataChannelId, Box<dyn INiagaraDataChannelHandler>>,
    pending_receiver_restarts: Vec<FNiagaraReceiverId>,
    restarted_receivers: Vec<FNiagaraReceiverId>,
    b_data_channels_enabled: bool,
    b_allow_lazy_handler_init: bool,
    b_is_dedicated_server: bool,
    b_is_initialized: bool,
    b_is_cleaned_up: bool,
}

impl Default for FNiagaraDataChannelManager {
    /// Construct a data channel manager matching UE 6 CVar defaults.
    fn default() -> Self {
        Self {
            channels: HashMap::new(),
            pending_receiver_restarts: Vec::new(),
            restarted_receivers: Vec::new(),
            b_data_channels_enabled: true,
            b_allow_lazy_handler_init: true,
            b_is_dedicated_server: false,
            b_is_initialized: false,
            b_is_cleaned_up: false,
        }
    }
}

impl FNiagaraDataChannelManager {
    /// Create a new data channel manager for a world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Configure whether data channels are globally enabled.
    pub fn set_data_channels_enabled(&mut self, enabled: bool) {
        self.b_data_channels_enabled = enabled;
    }

    /// Configure whether handlers are lazily initialized on lookup.
    pub fn set_allow_lazy_handler_init(&mut self, allow: bool) {
        self.b_allow_lazy_handler_init = allow;
    }

    /// Configure whether this world runs as a dedicated server (where handlers are suppressed).
    pub fn set_dedicated_server(&mut self, is_dedicated_server: bool) {
        self.b_is_dedicated_server = is_dedicated_server;
    }

    /// Return whether the manager needs initialization before processing channels.
    pub fn needs_init(&self) -> bool {
        !self.b_is_initialized
    }

    /// Initialize the manager for runtime channel execution.
    pub fn init(&mut self) {
        self.b_is_initialized = true;
        self.b_is_cleaned_up = false;
    }

    /// Clean up all active handlers and clear deferred receiver restarts.
    pub fn cleanup(&mut self) {
        for handler in self.channels.values_mut() {
            handler.cleanup();
        }
        self.channels.clear();
        self.pending_receiver_restarts.clear();
        self.b_is_cleaned_up = true;
        self.b_is_initialized = false;
    }

    /// Queue a receiver component for activation after all handlers finish ticking.
    pub fn queue_receiver_restart(&mut self, receiver: FNiagaraReceiverId) {
        if !self.pending_receiver_restarts.contains(&receiver) {
            self.pending_receiver_restarts.push(receiver);
        }
    }

    /// Return the receivers that were restarted during the most recent tick flush.
    pub fn restarted_receivers(&self) -> &[FNiagaraReceiverId] {
        &self.restarted_receivers
    }

    /// Register or replace a custom handler for `channel`.
    pub fn init_data_channel_with_handler(
        &mut self,
        channel: Arc<UNiagaraDataChannel>,
        mut handler: Box<dyn INiagaraDataChannelHandler>,
        b_force: bool,
    ) -> bool {
        if !self.b_data_channels_enabled || self.b_is_dedicated_server || !channel.is_valid() {
            return false;
        }
        if self.needs_init() {
            self.init();
        }
        let id = channel.id;
        if let Some(existing) = self.channels.get_mut(&id) {
            if !b_force {
                return true;
            }
            existing.cleanup();
        }
        handler.init(channel);
        self.channels.insert(id, handler);
        true
    }

    /// Initialize a channel using the default global handler if not already registered.
    pub fn init_data_channel(&mut self, channel: Arc<UNiagaraDataChannel>, b_force: bool) -> bool {
        self.init_data_channel_with_handler(
            channel,
            Box::new(FNiagaraDataChannelHandlerGlobal::new()),
            b_force,
        )
    }

    /// Remove and clean up the runtime handler for `channel_id`.
    pub fn remove_data_channel(&mut self, channel_id: FNiagaraDataChannelId) -> bool {
        if let Some(mut handler) = self.channels.remove(&channel_id) {
            handler.cleanup();
            true
        } else {
            false
        }
    }

    /// Find an existing handler, lazily initializing a default handler if enabled.
    pub fn find_or_lazy_init_handler(
        &mut self,
        channel: Arc<UNiagaraDataChannel>,
    ) -> Option<&mut (dyn INiagaraDataChannelHandler + 'static)> {
        let id = channel.id;
        if self.b_allow_lazy_handler_init && !self.channels.contains_key(&id) {
            self.init_data_channel(channel, false);
        }
        self.channels.get_mut(&id).map(Box::as_mut)
    }

    /// Look up an already initialized handler by channel ID.
    pub fn find_data_channel_handler(
        &self,
        channel_id: FNiagaraDataChannelId,
    ) -> Option<&(dyn INiagaraDataChannelHandler + 'static)> {
        self.channels.get(&channel_id).map(Box::as_ref)
    }

    /// Mutably look up an already initialized handler by channel ID.
    pub fn find_data_channel_handler_mut(
        &mut self,
        channel_id: FNiagaraDataChannelId,
    ) -> Option<&mut (dyn INiagaraDataChannelHandler + 'static)> {
        self.channels.get_mut(&channel_id).map(Box::as_mut)
    }

    /// Return the number of active runtime handlers.
    pub fn active_handler_count(&self) -> usize {
        self.channels.len()
    }

    /// Advance all registered data-channel handlers at frame start.
    pub fn begin_frame(&mut self, delta_seconds: f32) {
        if !self.b_data_channels_enabled {
            return;
        }
        if self.needs_init() {
            self.init();
        }
        for handler in self.channels.values_mut() {
            handler.begin_frame(delta_seconds);
        }
    }

    /// Tick all registered handlers and flush deferred receiver restarts afterward.
    pub fn tick<F>(&mut self, delta_seconds: f32, tick_group: ETickingGroup, mut on_restart: F)
    where
        F: FnMut(FNiagaraReceiverId) -> bool,
    {
        if self.b_data_channels_enabled {
            for handler in self.channels.values_mut() {
                handler.tick(delta_seconds, tick_group);
            }
            let queued = std::mem::take(&mut self.pending_receiver_restarts);
            self.restarted_receivers.clear();
            for receiver in queued {
                if on_restart(receiver) {
                    self.restarted_receivers.push(receiver);
                }
            }
        } else {
            for handler in self.channels.values_mut() {
                handler.cleanup();
            }
            self.channels.clear();
            self.pending_receiver_restarts.clear();
            self.restarted_receivers.clear();
        }
    }

    /// Advance all registered data-channel handlers at frame end.
    pub fn end_frame(&mut self, delta_seconds: f32) {
        if !self.b_data_channels_enabled {
            return;
        }
        for handler in self.channels.values_mut() {
            handler.end_frame(delta_seconds);
        }
    }
}
