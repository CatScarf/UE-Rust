use crate::uniform_partition_convolution::FUniformPartitionConvolutionFactory;
use std::sync::{Arc, Mutex, OnceLock};

/// Settings for creating a convolution algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FConvolutionSettings {
    pub b_enable_hardware_acceleration: bool,
    pub block_num_samples: i32,
    pub num_input_channels: i32,
    pub num_output_channels: i32,
    pub num_impulse_responses: i32,
    pub max_num_impulse_response_samples: i32,
}

impl Default for FConvolutionSettings {
    /// Create the engine default convolution settings.
    fn default() -> Self {
        Self {
            b_enable_hardware_acceleration: true,
            block_num_samples: 256,
            num_input_channels: 0,
            num_output_channels: 0,
            num_impulse_responses: 0,
            max_num_impulse_response_samples: 0,
        }
    }
}

/// Interface for convolution algorithms.
pub trait IConvolutionAlgorithm {
    /// Return the number of samples in one audio block.
    fn get_num_samples_in_block(&self) -> i32;
    /// Return the number of audio inputs.
    fn get_num_audio_inputs(&self) -> i32;
    /// Return the number of audio outputs.
    fn get_num_audio_outputs(&self) -> i32;
    /// Process one block of deinterleaved audio.
    fn process_audio_block(&mut self, in_samples: &[Vec<f32>], out_samples: &mut [Vec<f32>]);
    /// Reset internal history buffers.
    fn reset_audio_history(&mut self);
    /// Return the maximum supported impulse-response length.
    fn get_max_num_impulse_response_samples(&self) -> i32;
    /// Return the number of impulse responses.
    fn get_num_impulse_responses(&self) -> i32;
    /// Return the number of samples in one impulse response.
    fn get_num_impulse_response_samples(&self, in_impulse_response_index: i32) -> i32;
    /// Set one impulse response's samples.
    fn set_impulse_response(&mut self, in_impulse_response_index: i32, in_samples: &[f32]);
    /// Set one input/impulse/output matrix gain.
    fn set_matrix_gain(
        &mut self,
        in_audio_input_index: i32,
        in_impulse_response_index: i32,
        in_audio_output_index: i32,
        in_gain: f32,
    );
    /// Return one input/impulse/output matrix gain.
    fn get_matrix_gain(
        &self,
        in_audio_input_index: i32,
        in_impulse_response_index: i32,
        in_audio_output_index: i32,
    ) -> f32;
}

/// Interface for convolution algorithm factories.
pub trait IConvolutionAlgorithmFactory: Send + Sync {
    /// Return the factory name.
    fn get_factory_name(&self) -> &str;
    /// Return whether this factory uses hardware acceleration.
    fn is_hardware_accelerated(&self) -> bool;
    /// Return whether the factory supports the requested settings.
    fn are_convolution_settings_supported(&self, in_settings: &FConvolutionSettings) -> bool;
    /// Create a convolution algorithm for the requested settings.
    fn new_convolution_algorithm(
        &self,
        in_settings: &FConvolutionSettings,
    ) -> Option<Box<dyn IConvolutionAlgorithm>>;
}

/// Process-wide convolution factory registry.
fn convolution_factory_registry() -> &'static Mutex<Vec<Arc<dyn IConvolutionAlgorithmFactory>>> {
    static FACTORIES: OnceLock<Mutex<Vec<Arc<dyn IConvolutionAlgorithmFactory>>>> = OnceLock::new();
    FACTORIES.get_or_init(|| Mutex::new(vec![Arc::new(FUniformPartitionConvolutionFactory)]))
}

/// Register a convolution factory, replacing one with the same name.
pub fn register_convolution_factory(factory: Arc<dyn IConvolutionAlgorithmFactory>) {
    let mut factories = match convolution_factory_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    factories.retain(|existing| existing.get_factory_name() != factory.get_factory_name());
    factories.push(factory);
}

/// Unregister a convolution factory by name.
pub fn unregister_convolution_factory(factory_name: &str) {
    let mut factories = match convolution_factory_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    factories.retain(|factory| factory.get_factory_name() != factory_name);
}

/// Remove all registered convolution factories.
/// Restore built-in convolution factories in the global registry.
pub fn register_default_convolution_factories() {
    register_convolution_factory(Arc::new(FUniformPartitionConvolutionFactory));
}

pub fn clear_convolution_factories() {
    let mut factories = match convolution_factory_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    factories.clear();
}

/// Convolution algorithm factory selection.
pub struct FConvolutionFactory;

impl FConvolutionFactory {
    /// Name that selects any registered convolution algorithm factory.
    pub const ANY_ALGORITHM_FACTORY: &'static str = "AnyAlgorithmFactory";

    /// Create a convolution algorithm from the best matching registered factory.
    pub fn new_convolution_algorithm(
        in_settings: &FConvolutionSettings,
        in_algorithm_factory_name: Option<&str>,
    ) -> Option<Box<dyn IConvolutionAlgorithm>> {
        let mut factories = {
            let guard = match convolution_factory_registry().lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.clone()
        };
        if factories.is_empty() {
            return None;
        }
        if let Some(requested_name) = in_algorithm_factory_name
            && requested_name != Self::ANY_ALGORITHM_FACTORY
        {
            factories.retain(|factory| factory.get_factory_name() == requested_name);
            if factories.is_empty() {
                return None;
            }
        }
        if !in_settings.b_enable_hardware_acceleration {
            factories.retain(|factory| !factory.is_hardware_accelerated());
        }
        factories.sort_by_key(|factory| !factory.is_hardware_accelerated());
        for factory in factories {
            if factory.are_convolution_settings_supported(in_settings)
                && let Some(algorithm) = factory.new_convolution_algorithm(in_settings)
            {
                return Some(algorithm);
            }
        }
        None
    }
}
