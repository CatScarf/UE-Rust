use std::sync::{Arc, Mutex};

/// Audio endpoint role matching `EAudioDeviceChangedRole`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioDeviceChangedRole {
    #[default]
    Invalid,
    Console,
    Multimedia,
    Communications,
    Count,
}

/// Platform audio device role mapped from OS backends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioDeviceRole {
    #[default]
    Unknown,
    Console,
    Multimedia,
    Communications,
}

/// Audio endpoint state matching `EAudioDeviceChangedState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioDeviceChangedState {
    #[default]
    Invalid,
    Active,
    Disabled,
    NotPresent,
    Unplugged,
    Count,
}

/// Platform audio device state mapped from OS backends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioDeviceState {
    #[default]
    Unknown,
    Active,
    Disabled,
    NotPresent,
    Unplugged,
}

/// Recorded device change notifications dispatched by `UAudioDeviceNotificationSubsystem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FDeviceNotificationEvent {
    DefaultCaptureDeviceChanged(EAudioDeviceChangedRole, String),
    DefaultRenderDeviceChanged(EAudioDeviceChangedRole, String),
    DeviceAdded(String),
    DeviceRemoved(String),
    DeviceStateChanged(String, EAudioDeviceChangedState),
    DeviceSwitched(String),
}

type RoleDeviceCb = Box<dyn FnMut(EAudioDeviceChangedRole, &str) + Send>;
type DeviceIdCb = Box<dyn FnMut(&str) + Send>;
type DeviceStateCb = Box<dyn FnMut(&str, EAudioDeviceChangedState) + Send>;

/// Broadcasts audio hardware endpoint changes matching `UAudioDeviceNotificationSubsystem`.
#[derive(Default)]
pub struct UAudioDeviceNotificationSubsystem {
    next_handle_id: u64,
    default_capture_listeners: Vec<(u64, RoleDeviceCb)>,
    default_render_listeners: Vec<(u64, RoleDeviceCb)>,
    device_added_listeners: Vec<(u64, DeviceIdCb)>,
    device_removed_listeners: Vec<(u64, DeviceIdCb)>,
    device_state_listeners: Vec<(u64, DeviceStateCb)>,
    device_switched_listeners: Vec<(u64, DeviceIdCb)>,
    history: Arc<Mutex<Vec<FDeviceNotificationEvent>>>,
}

impl UAudioDeviceNotificationSubsystem {
    /// Create a device notification subsystem instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all registered listeners and recorded history on shutdown.
    pub fn deinitialize(&mut self) {
        self.default_capture_listeners.clear();
        self.default_render_listeners.clear();
        self.device_added_listeners.clear();
        self.device_removed_listeners.clear();
        self.device_state_listeners.clear();
        self.device_switched_listeners.clear();
    }

    /// Map a platform device role to the blueprint-exposed role enum.
    pub fn get_device_changed_role(in_role: EAudioDeviceRole) -> EAudioDeviceChangedRole {
        match in_role {
            EAudioDeviceRole::Console => EAudioDeviceChangedRole::Console,
            EAudioDeviceRole::Multimedia => EAudioDeviceChangedRole::Multimedia,
            EAudioDeviceRole::Communications => EAudioDeviceChangedRole::Communications,
            EAudioDeviceRole::Unknown => EAudioDeviceChangedRole::Invalid,
        }
    }

    /// Map a platform device state to the blueprint-exposed state enum.
    pub fn get_device_changed_state(in_state: EAudioDeviceState) -> EAudioDeviceChangedState {
        match in_state {
            EAudioDeviceState::Active => EAudioDeviceChangedState::Active,
            EAudioDeviceState::Disabled => EAudioDeviceChangedState::Disabled,
            EAudioDeviceState::NotPresent => EAudioDeviceChangedState::NotPresent,
            EAudioDeviceState::Unplugged => EAudioDeviceChangedState::Unplugged,
            EAudioDeviceState::Unknown => EAudioDeviceChangedState::Invalid,
        }
    }

    /// Register a callback invoked when a render device is removed.
    pub fn add_device_removed_listener(
        &mut self,
        callback: impl FnMut(&str) + Send + 'static,
    ) -> u64 {
        let id = self.next_id();
        self.device_removed_listeners.push((id, Box::new(callback)));
        id
    }

    /// Register a callback invoked when a render device state changes.
    pub fn add_device_state_changed_listener(
        &mut self,
        callback: impl FnMut(&str, EAudioDeviceChangedState) + Send + 'static,
    ) -> u64 {
        let id = self.next_id();
        self.device_state_listeners.push((id, Box::new(callback)));
        id
    }

    /// Register a callback invoked when a render device is added or switched.
    pub fn add_device_added_listener(
        &mut self,
        callback: impl FnMut(&str) + Send + 'static,
    ) -> u64 {
        let id = self.next_id();
        self.device_added_listeners.push((id, Box::new(callback)));
        id
    }

    /// Remove any registered listener by handle id.
    pub fn remove_listener(&mut self, handle_id: u64) {
        self.default_capture_listeners
            .retain(|(id, _)| *id != handle_id);
        self.default_render_listeners
            .retain(|(id, _)| *id != handle_id);
        self.device_added_listeners
            .retain(|(id, _)| *id != handle_id);
        self.device_removed_listeners
            .retain(|(id, _)| *id != handle_id);
        self.device_state_listeners
            .retain(|(id, _)| *id != handle_id);
        self.device_switched_listeners
            .retain(|(id, _)| *id != handle_id);
    }

    /// Notify listeners when the default capture endpoint changes.
    pub fn on_default_capture_device_changed(
        &mut self,
        in_audio_device_role: EAudioDeviceRole,
        device_id: &str,
    ) {
        let role = Self::get_device_changed_role(in_audio_device_role);
        self.record(FDeviceNotificationEvent::DefaultCaptureDeviceChanged(
            role,
            device_id.to_string(),
        ));
        for (_, cb) in &mut self.default_capture_listeners {
            cb(role, device_id);
        }
    }

    /// Notify listeners when the default render endpoint changes.
    pub fn on_default_render_device_changed(
        &mut self,
        in_audio_device_role: EAudioDeviceRole,
        device_id: &str,
    ) {
        let role = Self::get_device_changed_role(in_audio_device_role);
        self.record(FDeviceNotificationEvent::DefaultRenderDeviceChanged(
            role,
            device_id.to_string(),
        ));
        for (_, cb) in &mut self.default_render_listeners {
            cb(role, device_id);
        }
    }

    /// Notify listeners when a render device is added (ignoring non-render endpoints).
    pub fn on_device_added(&mut self, device_id: &str, b_is_render_device: bool) {
        if !b_is_render_device {
            return;
        }
        self.record(FDeviceNotificationEvent::DeviceAdded(device_id.to_string()));
        for (_, cb) in &mut self.device_added_listeners {
            cb(device_id);
        }
    }

    /// Notify listeners when a render device is removed (ignoring non-render endpoints).
    pub fn on_device_removed(&mut self, device_id: &str, b_is_render_device: bool) {
        if !b_is_render_device {
            return;
        }
        self.record(FDeviceNotificationEvent::DeviceRemoved(
            device_id.to_string(),
        ));
        for (_, cb) in &mut self.device_removed_listeners {
            cb(device_id);
        }
    }

    /// Notify listeners when a render device changes operational state.
    pub fn on_device_state_changed(
        &mut self,
        device_id: &str,
        in_state: EAudioDeviceState,
        b_is_render_device: bool,
    ) {
        if !b_is_render_device {
            return;
        }
        let new_state = Self::get_device_changed_state(in_state);
        self.record(FDeviceNotificationEvent::DeviceStateChanged(
            device_id.to_string(),
            new_state,
        ));
        for (_, cb) in &mut self.device_state_listeners {
            cb(device_id, new_state);
        }
    }

    /// Notify listeners when the mixer switches output devices.
    pub fn on_device_switched(&mut self, device_id: &str) {
        self.record(FDeviceNotificationEvent::DeviceSwitched(
            device_id.to_string(),
        ));
        for (_, cb) in &mut self.device_switched_listeners {
            cb(device_id);
        }
    }

    /// Return a snapshot of recorded events dispatched through this subsystem.
    pub fn recorded_events(&self) -> Vec<FDeviceNotificationEvent> {
        self.history
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn next_id(&mut self) -> u64 {
        self.next_handle_id += 1;
        self.next_handle_id
    }

    fn record(&self, event: FDeviceNotificationEvent) {
        self.history
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(event);
    }
}
