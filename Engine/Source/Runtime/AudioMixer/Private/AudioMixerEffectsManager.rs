use crate::submix::{
    FAudioEffectParameters, FMixerSubmix, FSoundEffectSubmixPtr, lock_effect, lock_submix,
};
use std::sync::{Arc, Mutex};

/// Backwards-compatible manager that routes effect parameters to submix effects.
pub struct FAudioMixerEffectsManager {
    master_reverb_submix: Option<Arc<Mutex<FMixerSubmix>>>,
    master_eq_submix: Option<Arc<Mutex<FMixerSubmix>>>,
    invalid_reverb_effect: Option<FSoundEffectSubmixPtr>,
    invalid_eq_effect: Option<FSoundEffectSubmixPtr>,
}

impl FAudioMixerEffectsManager {
    /// Create the manager with optional master reverb and EQ submixes.
    pub fn new(
        master_reverb_submix: Option<Arc<Mutex<FMixerSubmix>>>,
        master_eq_submix: Option<Arc<Mutex<FMixerSubmix>>>,
    ) -> Self {
        Self {
            master_reverb_submix,
            master_eq_submix,
            invalid_reverb_effect: None,
            invalid_eq_effect: None,
        }
    }

    /// Replace the master reverb submix used by the manager.
    pub fn set_master_reverb_submix(&mut self, submix: Option<Arc<Mutex<FMixerSubmix>>>) {
        self.master_reverb_submix = submix;
    }

    /// Replace the master EQ submix used by the manager.
    pub fn set_master_eq_submix(&mut self, submix: Option<Arc<Mutex<FMixerSubmix>>>) {
        self.master_eq_submix = submix;
    }

    /// Send reverb parameters to the first effect of the master reverb submix.
    pub fn set_reverb_effect_parameters(
        &mut self,
        in_effect_parameters: &FAudioEffectParameters,
    ) -> Result<(), String> {
        let Some(submix) = self.master_reverb_submix.clone() else {
            return Ok(());
        };
        let effect = lock_submix(&submix).get_submix_effect(0);
        let Some(effect) = effect else {
            self.invalid_reverb_effect = None;
            return Err(
                "Failed to update reverb parameters: master reverb submix has no effect at index 0"
                    .into(),
            );
        };
        let supports = lock_effect(&effect).supports_default_reverb();
        let accepted = supports && lock_effect(&effect).set_parameters(in_effect_parameters);
        if supports && accepted {
            self.invalid_reverb_effect = None;
            return Ok(());
        }
        let repeated = self
            .invalid_reverb_effect
            .as_ref()
            .is_some_and(|previous| Arc::ptr_eq(previous, &effect));
        self.invalid_reverb_effect = Some(effect);
        Err(if repeated {
            "Failed to update reverb parameters on Default Reverb Submix: effect does not support default reverb"
                .into()
        } else {
            "Failed to update reverb parameters on Default Reverb Submix: ensure the first submix effect is a supported type"
                .into()
        })
    }

    /// Send EQ parameters to the first effect of the master EQ submix.
    pub fn set_eq_effect_parameters(
        &mut self,
        in_effect_parameters: &FAudioEffectParameters,
    ) -> Result<(), String> {
        let Some(submix) = self.master_eq_submix.clone() else {
            return Ok(());
        };
        let effect = lock_submix(&submix).get_submix_effect(0);
        let Some(effect) = effect else {
            self.invalid_eq_effect = None;
            return Err(
                "Failed to update EQ parameters: master EQ submix has no effect at index 0".into(),
            );
        };
        let supports = lock_effect(&effect).supports_default_eq();
        let accepted = supports && lock_effect(&effect).set_parameters(in_effect_parameters);
        if supports && accepted {
            self.invalid_eq_effect = None;
            return Ok(());
        }
        let repeated = self
            .invalid_eq_effect
            .as_ref()
            .is_some_and(|previous| Arc::ptr_eq(previous, &effect));
        self.invalid_eq_effect = Some(effect);
        Err(if repeated {
            "Failed to update EQ parameters on legacy Default EQ Submix: effect does not support default EQ"
                .into()
        } else {
            "Failed to update EQ parameters on legacy Default EQ Submix: ensure the first submix effect is a supported type"
                .into()
        })
    }

    /// Radio effect support is deprecated and ignored.
    pub fn set_radio_effect_parameters(
        &mut self,
        _in_effect_parameters: &FAudioEffectParameters,
    ) -> Result<(), String> {
        Ok(())
    }
}
