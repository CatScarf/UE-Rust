use crate::niagara_simulation_task_priority::ENiagaraTickingGroup;

/// Resource access mode matching `ENiagaraResourceAccess`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraResourceAccess {
    #[default]
    ReadOnly,
    WriteOnly,
    ReadWrite,
}

/// Legacy search parameters matching `FNiagaraDataChannelSearchParameters`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataChannelSearchParameters {
    pub owning_component_id: Option<u64>,
    pub location: [f64; 3],
    pub override_location: bool,
}

/// Access context instance matching `FNDCAccessContextInst` / `FNDCAccessContextLegacy`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNdcAccessContextInst {
    pub context_type_name: String,
    pub owner_component_id: Option<u64>,
    pub location: [f64; 3],
    pub override_location: bool,
    pub valid: bool,
}

/// Update notification payload matching `FNiagaraDataChannelUpdateContext`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDataChannelUpdateContext {
    pub channel_data_id: u64,
    pub first_new_data_index: i32,
    pub last_new_data_index: i32,
    pub new_element_count: i32,
}

/// Registered subscriber entry matching `UNiagaraDataChannelHandler::FChannelSubscription`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNdcChannelSubscription {
    pub subscription_token: i32,
    pub subscriber_id: u64,
    pub access_context: Option<FNdcAccessContextInst>,
    pub search_params: FNiagaraDataChannelSearchParameters,
    pub compactable: bool,
}

/// Dispatched notification record captured when `NotifySubscribers` matches a subscriber.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNdcDeliveredNotification {
    pub subscription_token: i32,
    pub subscriber_id: u64,
    pub context: FNiagaraDataChannelUpdateContext,
}

/// Tracked data channel storage entry representing `WeakDataArray` elements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNdcTrackedData {
    pub data_id: u64,
    pub alive: bool,
    pub rt_proxy_initialized: bool,
}

/// Base Niagara data channel handler matching UE `UNiagaraDataChannelHandler`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataChannelHandler {
    pub data_channel_id: u64,
    pub expected_access_context_type: String,
    pub cached_layout_version: u32,
    pub current_tg: ENiagaraTickingGroup,
    pub has_reader: bool,
    pub has_writer: bool,
    pub marked_garbage: bool,
    pub rt_fence_complete: bool,
    pub subscriber_tokens: i32,
    pub next_data_id: u64,
    pub subscriptions: Vec<FNdcChannelSubscription>,
    pub tracked_data: Vec<FNdcTrackedData>,
    pub access_context_warnings: Vec<String>,
}

impl UNiagaraDataChannelHandler {
    /// Initialize handler from a data channel definition matching `Init`.
    pub fn init(
        &mut self,
        data_channel_id: u64,
        access_context_type: impl Into<String>,
        layout_version: u32,
    ) {
        self.data_channel_id = data_channel_id;
        self.expected_access_context_type = access_context_type.into();
        self.cached_layout_version = layout_version;
        self.marked_garbage = false;
        self.rt_fence_complete = true;
    }

    /// Tear down reader/writer and mark handler garbage matching `Cleanup` and `BeginDestroy`.
    pub fn begin_destroy(&mut self) {
        self.cleanup();
        self.rt_fence_complete = false;
    }

    /// Release reader and writer handles and mark as garbage matching `Cleanup`.
    pub fn cleanup(&mut self) {
        self.has_reader = false;
        self.has_writer = false;
        self.marked_garbage = true;
    }

    /// Return whether render-thread fence has finished matching `IsReadyForFinishDestroy`.
    pub fn is_ready_for_finish_destroy(&self) -> bool {
        self.rt_fence_complete
    }

    /// Reset current tick group to PrePhysics and compact dead weak data matching `BeginFrame`.
    pub fn begin_frame(&mut self, _delta_time: f32) {
        self.current_tg = ENiagaraTickingGroup::PrePhysics;
        let mut idx = 0usize;
        while idx < self.tracked_data.len() {
            if !self.tracked_data[idx].alive {
                self.tracked_data.swap_remove(idx);
            } else {
                idx += 1;
            }
        }
    }

    /// Update active tick group matching `Tick`.
    pub fn tick(&mut self, _delta_time: f32, tick_group: ENiagaraTickingGroup) {
        self.current_tg = tick_group;
    }

    /// Refresh cached layout version matching `OnDataChannelLayoutChanged`.
    pub fn on_data_channel_layout_changed(&mut self, new_layout_version: Option<u32>) {
        self.cached_layout_version = new_layout_version.unwrap_or(0);
    }

    /// Ensure and mark reader allocated matching `GetDataChannelReader`.
    pub fn ensure_reader(&mut self) -> bool {
        self.has_reader = true;
        self.has_reader
    }

    /// Ensure and mark writer allocated matching `GetDataChannelWriter`.
    pub fn ensure_writer(&mut self) -> bool {
        self.has_writer = true;
        self.has_writer
    }

    /// Create and register a new data block matching `CreateData`.
    pub fn create_data(&mut self) -> u64 {
        self.next_data_id += 1;
        let id = self.next_data_id;
        self.tracked_data.push(FNdcTrackedData {
            data_id: id,
            alive: true,
            rt_proxy_initialized: true,
        });
        id
    }

    /// Subscribe using an access context matching `SubscribeToDataChannelUpdates_WithContext`.
    pub fn subscribe_with_context(
        &mut self,
        subscriber_id: Option<u64>,
        access_context: FNdcAccessContextInst,
    ) -> i32 {
        let Some(sub_id) = subscriber_id else {
            return -1;
        };
        self.subscriber_tokens += 1;
        let token = self.subscriber_tokens;
        self.subscriptions.push(FNdcChannelSubscription {
            subscription_token: token,
            subscriber_id: sub_id,
            access_context: Some(access_context),
            search_params: FNiagaraDataChannelSearchParameters::default(),
            compactable: false,
        });
        token
    }

    /// Subscribe using legacy search parameters matching `SubscribeToDataChannelUpdates`.
    pub fn subscribe_legacy(
        &mut self,
        subscriber_id: Option<u64>,
        search_params: FNiagaraDataChannelSearchParameters,
    ) -> i32 {
        let Some(sub_id) = subscriber_id else {
            return -1;
        };
        self.subscriber_tokens += 1;
        let token = self.subscriber_tokens;
        self.subscriptions.push(FNdcChannelSubscription {
            subscription_token: token,
            subscriber_id: sub_id,
            access_context: None,
            search_params,
            compactable: false,
        });
        token
    }

    /// Unsubscribe a matching token via swap-remove matching `UnsubscribeFromDataChannelUpdates`.
    pub fn unsubscribe(&mut self, unsubscribe_token: i32) -> bool {
        if let Some(pos) = self
            .subscriptions
            .iter()
            .position(|s| s.subscription_token == unsubscribe_token)
        {
            self.subscriptions.swap_remove(pos);
            return true;
        }
        false
    }

    /// Verify access context type matches the channel's expected type (`VerifyAccessContext`).
    pub fn verify_access_context(&mut self, access_context: &FNdcAccessContextInst) -> bool {
        if !self.expected_access_context_type.is_empty()
            && access_context.context_type_name != self.expected_access_context_type
        {
            self.access_context_warnings.push(format!(
                "Expected {} got {}",
                self.expected_access_context_type, access_context.context_type_name
            ));
            return false;
        }
        true
    }

    /// Convert a legacy access context to `FNiagaraDataChannelSearchParameters` (`FindData`).
    pub fn convert_access_context_to_search_params(
        &mut self,
        access_context: &FNdcAccessContextInst,
    ) -> Option<FNiagaraDataChannelSearchParameters> {
        if !access_context.valid {
            return None;
        }
        self.verify_access_context(access_context);
        Some(FNiagaraDataChannelSearchParameters {
            owning_component_id: access_context.owner_component_id,
            location: access_context.location,
            override_location: access_context.override_location,
        })
    }

    /// Notify active subscribers whose resolved data matches `source_data_id` (`NotifySubscribers`).
    pub fn notify_subscribers<F>(
        &mut self,
        source_data_id: u64,
        start_index: i32,
        num_new_elements: i32,
        mut resolve_data: F,
    ) -> Vec<FNdcDeliveredNotification>
    where
        F: FnMut(&FNdcChannelSubscription) -> Option<u64>,
    {
        if num_new_elements == 0 || self.subscriptions.is_empty() || start_index < 0 {
            return Vec::new();
        }
        self.ensure_reader();
        let update_ctx = FNiagaraDataChannelUpdateContext {
            channel_data_id: source_data_id,
            first_new_data_index: start_index,
            last_new_data_index: start_index + num_new_elements - 1,
            new_element_count: num_new_elements,
        };
        let mut delivered = Vec::new();
        let mut idx = self.subscriptions.len();
        while idx > 0 {
            idx -= 1;
            if self.subscriptions[idx].compactable {
                self.subscriptions.remove(idx);
                continue;
            }
            if resolve_data(&self.subscriptions[idx]) == Some(source_data_id) {
                delivered.push(FNdcDeliveredNotification {
                    subscription_token: self.subscriptions[idx].subscription_token,
                    subscriber_id: self.subscriptions[idx].subscriber_id,
                    context: update_ctx.clone(),
                });
            }
        }
        delivered
    }

    /// Destroy all render-thread proxies matching `OnComputeDispatchInterfaceDestroyed`.
    pub fn on_compute_dispatch_interface_destroyed(&mut self) {
        for data in &mut self.tracked_data {
            if data.alive {
                data.rt_proxy_initialized = false;
            }
        }
    }
}
