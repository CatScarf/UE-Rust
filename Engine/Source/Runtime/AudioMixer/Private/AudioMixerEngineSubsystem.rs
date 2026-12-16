use crate::FMixerSourceManager;
use crate::mixer_device::FMixerDevice;
use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

/// Game-thread audio engine subsystem base exposing the owning `FMixerDevice` and `FMixerSourceManager`.
#[derive(Clone, Default)]
pub struct UAudioMixerEngineSubsystem {
    mixer_device: Option<Rc<RefCell<FMixerDevice>>>,
}

impl UAudioMixerEngineSubsystem {
    /// Construct an unbound audio mixer engine subsystem.
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind this subsystem to a shared game-thread mixer device instance.
    pub fn attach_mixer_device(&mut self, device: Rc<RefCell<FMixerDevice>>) {
        self.mixer_device = Some(device);
    }

    /// Return whether an owning `FMixerDevice` is currently attached.
    pub fn has_mixer_device(&self) -> bool {
        self.mixer_device.is_some()
    }

    /// Borrow the owning `FMixerDevice`, if attached.
    pub fn borrow_mixer_device(&self) -> Option<Ref<'_, FMixerDevice>> {
        self.mixer_device.as_ref().map(|dev| dev.borrow())
    }

    /// Mutably borrow the owning `FMixerDevice`, if attached.
    pub fn borrow_mixer_device_mut(&self) -> Option<RefMut<'_, FMixerDevice>> {
        self.mixer_device.as_ref().map(|dev| dev.borrow_mut())
    }

    /// Execute a read-only closure against the attached `FMixerDevice`.
    pub fn get_mixer_device<R>(&self, reader: impl FnOnce(&FMixerDevice) -> R) -> Option<R> {
        let guard = self.borrow_mixer_device()?;
        Some(reader(&guard))
    }

    /// Execute a mutating closure against the attached `FMixerDevice`.
    pub fn get_mutable_mixer_device<R>(
        &self,
        writer: impl FnOnce(&mut FMixerDevice) -> R,
    ) -> Option<R> {
        let mut guard = self.borrow_mixer_device_mut()?;
        Some(writer(&mut guard))
    }

    /// Execute a read-only closure against the attached device's `FMixerSourceManager`.
    pub fn get_source_manager<R>(
        &self,
        reader: impl FnOnce(&FMixerSourceManager) -> R,
    ) -> Option<R> {
        let guard = self.borrow_mixer_device()?;
        Some(reader(guard.get_source_manager()))
    }

    /// Execute a mutating closure against the attached device's `FMixerSourceManager`.
    pub fn get_mutable_source_manager<R>(
        &self,
        writer: impl FnOnce(&mut FMixerSourceManager) -> R,
    ) -> Option<R> {
        let mut guard = self.borrow_mixer_device_mut()?;
        Some(writer(guard.get_source_manager_mut()))
    }
}
