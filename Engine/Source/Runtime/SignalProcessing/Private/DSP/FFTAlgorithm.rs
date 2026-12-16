use crate::vector_fft::{FFallbackFFTFactory, FVectorFFTFactory};
use std::sync::{Arc, Mutex, OnceLock};

/// Describes how FFT output values are scaled relative to equal-energy input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EFFTScaling {
    None,
    MultipliedByFFTSize,
    MultipliedBySqrtFFTSize,
    DividedByFFTSize,
    DividedBySqrtFFTSize,
}

/// Settings describing an FFT engine instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FFFTSettings {
    pub log2_size: i32,
    pub arrays_128_bit_aligned: bool,
    pub enable_hardware_acceleration: bool,
}

/// Interface implemented by windowed FFT algorithms.
pub trait IFFTAlgorithm {
    /// Return the transform length in time-domain real samples.
    fn size(&self) -> i32;
    /// Return the expected input slice length in floats.
    fn num_input_floats(&self) -> i32 {
        self.size()
    }
    /// Return the expected output complex slice length in floats (`Size + 2`).
    fn num_output_floats(&self) -> i32 {
        self.size() + 2
    }
    /// Describe the scaling applied by `forward_real_to_complex`.
    fn forward_scaling(&self) -> EFFTScaling;
    /// Describe the scaling applied by `inverse_complex_to_real`.
    fn inverse_scaling(&self) -> EFFTScaling;
    /// Compute the forward transform of a real buffer into interleaved complex bins.
    fn forward_real_to_complex(&mut self, in_real: &[f32], out_complex: &mut [f32]);
    /// Compute the inverse transform of interleaved complex bins into a real buffer.
    fn inverse_complex_to_real(&mut self, in_complex: &[f32], out_real: &mut [f32]);
    /// Compute forward transforms across a batch of buffers.
    fn batch_forward_real_to_complex(&mut self, in_real: &[&[f32]], out_complex: &mut [&mut [f32]]);
    /// Compute inverse transforms across a batch of buffers.
    fn batch_inverse_complex_to_real(&mut self, in_complex: &[&[f32]], out_real: &mut [&mut [f32]]);
}

/// Factory interface for constructing `IFFTAlgorithm` implementations.
pub trait IFFTAlgorithmFactory: Send + Sync {
    /// Return the unique factory name used by explicit factory selection.
    fn get_factory_name(&self) -> &str;
    /// Return whether algorithms created by this factory use hardware acceleration.
    fn is_hardware_accelerated(&self) -> bool;
    /// Return whether algorithms created by this factory require 128-bit alignment.
    fn expects_128_bit_aligned_arrays(&self) -> bool;
    /// Return whether the factory can construct an algorithm for `in_settings`.
    fn are_fft_settings_supported(&self, in_settings: &FFFTSettings) -> bool;
    /// Construct a new FFT algorithm for `in_settings`.
    fn new_fft_algorithm(&self, in_settings: &FFFTSettings) -> Option<Box<dyn IFFTAlgorithm>>;
}

/// Return the default built-in factories registered by `SignalProcessing`.
fn default_fft_factories() -> Vec<Arc<dyn IFFTAlgorithmFactory>> {
    vec![Arc::new(FVectorFFTFactory), Arc::new(FFallbackFFTFactory)]
}

/// Process-wide FFT algorithm factory registry seeded with built-in software factories.
fn fft_factory_registry() -> &'static Mutex<Vec<Arc<dyn IFFTAlgorithmFactory>>> {
    static FACTORIES: OnceLock<Mutex<Vec<Arc<dyn IFFTAlgorithmFactory>>>> = OnceLock::new();
    FACTORIES.get_or_init(|| Mutex::new(default_fft_factories()))
}

/// Register an FFT factory, replacing any existing entry with the same name.
pub fn register_fft_factory(factory: Arc<dyn IFFTAlgorithmFactory>) {
    let mut factories = match fft_factory_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    factories.retain(|existing| existing.get_factory_name() != factory.get_factory_name());
    factories.push(factory);
}

/// Unregister an FFT factory matching `factory_name`.
pub fn unregister_fft_factory(factory_name: &str) {
    let mut factories = match fft_factory_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    factories.retain(|factory| factory.get_factory_name() != factory_name);
}

/// Remove all registered FFT factories from the process registry.
pub fn clear_fft_factories() {
    let mut factories = match fft_factory_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    factories.clear();
}

/// Restore built-in FFT factories in the global registry.
pub fn register_default_fft_factories() {
    for factory in default_fft_factories() {
        register_fft_factory(factory);
    }
}

/// Return internal software priority rank matching UE `FFTAlgorithm.cpp`.
fn internal_factory_priority(factory_name: &str) -> usize {
    match factory_name {
        "FVectorFFTFactory" => 0,
        "OriginalFFT_Deprecated" => 1,
        _ => usize::MAX,
    }
}

/// Gather and sort factories matching `in_settings` and optional factory name.
fn prioritized_supporting_factories(
    in_settings: &FFFTSettings,
    in_algorithm_factory_name: Option<&str>,
) -> Vec<Arc<dyn IFFTAlgorithmFactory>> {
    let mut factories = {
        let guard = match fft_factory_registry().lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.clone()
    };
    if let Some(requested_name) = in_algorithm_factory_name
        && requested_name != FFFTFactory::ANY_ALGORITHM_FACTORY
    {
        factories.retain(|factory| factory.get_factory_name() == requested_name);
    }
    if !in_settings.enable_hardware_acceleration {
        factories.retain(|factory| !factory.is_hardware_accelerated());
    }
    if !in_settings.arrays_128_bit_aligned {
        factories.retain(|factory| !factory.expects_128_bit_aligned_arrays());
    }
    factories.retain(|factory| factory.are_fft_settings_supported(in_settings));
    factories.sort_by(|left, right| {
        right
            .is_hardware_accelerated()
            .cmp(&left.is_hardware_accelerated())
            .then_with(|| {
                right
                    .expects_128_bit_aligned_arrays()
                    .cmp(&left.expects_128_bit_aligned_arrays())
            })
            .then_with(|| {
                let left_rank = internal_factory_priority(left.get_factory_name());
                let right_rank = internal_factory_priority(right.get_factory_name());
                left_rank.cmp(&right_rank)
            })
    });
    factories
}

/// Default entry point for selecting and instantiating `IFFTAlgorithm` implementations.
pub struct FFFTFactory;

impl FFFTFactory {
    /// Modular feature identifier for FFT factories.
    pub const MODULAR_FEATURE_NAME: &'static str = "AudioFFTAlgorithmFactory";
    /// Sentinel factory name accepting any compatible implementation.
    pub const ANY_ALGORITHM_FACTORY: &'static str = "AnyAlgorithmFactory";

    /// Instantiate the highest-priority FFT algorithm supporting `in_settings`.
    pub fn new_fft_algorithm(
        in_settings: &FFFTSettings,
        in_algorithm_factory_name: Option<&str>,
    ) -> Option<Box<dyn IFFTAlgorithm>> {
        let factories = prioritized_supporting_factories(in_settings, in_algorithm_factory_name);
        for factory in factories {
            if let Some(algorithm) = factory.new_fft_algorithm(in_settings) {
                return Some(algorithm);
            }
        }
        None
    }

    /// Instantiate a default hardware-permissive FFT algorithm for `1 << log2_size`.
    pub fn new_fft_for_log2_size(log2_size: i32) -> Option<Box<dyn IFFTAlgorithm>> {
        let settings = FFFTSettings {
            log2_size,
            arrays_128_bit_aligned: true,
            enable_hardware_acceleration: true,
        };
        Self::new_fft_algorithm(&settings, None)
    }

    /// Return whether at least one registered factory supports `in_settings`.
    pub fn are_fft_settings_supported(
        in_settings: &FFFTSettings,
        in_algorithm_factory_name: Option<&str>,
    ) -> bool {
        !prioritized_supporting_factories(in_settings, in_algorithm_factory_name).is_empty()
    }
}
