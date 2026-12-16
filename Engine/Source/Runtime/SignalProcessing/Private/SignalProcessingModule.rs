use crate::convolution_algorithm::IConvolutionAlgorithmFactory;
use crate::fft_algorithm::IFFTAlgorithmFactory;
use crate::uniform_partition_convolution::FUniformPartitionConvolutionFactory;
use crate::vector_fft::FVectorFFTFactory;

/// Modular feature key matching `IFFTAlgorithmFactory::GetModularFeatureName()`.
pub const FFT_ALGORITHM_FEATURE_NAME: &str = "FFTAlgorithm";
/// Modular feature key matching `IConvolutionAlgorithmFactory::GetModularFeatureName()`.
pub const CONVOLUTION_ALGORITHM_FEATURE_NAME: &str = "ConvolutionAlgorithm";

/// Registered modular feature entry tracked by `FSignalProcessingModule`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FRegisteredSignalFeature {
    pub feature_name: &'static str,
    pub factory_name: &'static str,
}

/// SignalProcessing module lifecycle owner matching UE `Audio::FSignalProcessingModule`.
#[derive(Default)]
pub struct FSignalProcessingModule {
    pub vector_fft_factory: Option<FVectorFFTFactory>,
    pub uniform_partition_convolution_factory: Option<FUniformPartitionConvolutionFactory>,
    pub registered_features: Vec<FRegisteredSignalFeature>,
    pub is_started: bool,
}

impl FSignalProcessingModule {
    /// Register VectorFFT and UniformPartitionConvolution modular features (`StartupModule`).
    pub fn startup_module(&mut self) {
        if self.is_started {
            return;
        }
        let fft_factory = FVectorFFTFactory;
        let conv_factory = FUniformPartitionConvolutionFactory;
        let fft_name = match fft_factory.get_factory_name() {
            "FVectorFFTFactory" => "FVectorFFTFactory",
            _ => "VectorFFT",
        };
        let conv_name = match conv_factory.get_factory_name() {
            "UniformPartitionConvolutionFactory" => "UniformPartitionConvolutionFactory",
            _ => "UniformPartitionConvolution",
        };
        self.registered_features.push(FRegisteredSignalFeature {
            feature_name: FFT_ALGORITHM_FEATURE_NAME,
            factory_name: fft_name,
        });
        self.registered_features.push(FRegisteredSignalFeature {
            feature_name: CONVOLUTION_ALGORITHM_FEATURE_NAME,
            factory_name: conv_name,
        });
        self.vector_fft_factory = Some(fft_factory);
        self.uniform_partition_convolution_factory = Some(conv_factory);
        self.is_started = true;
    }

    /// Unregister modular features and release factories (`ShutdownModule`).
    pub fn shutdown_module(&mut self) {
        if !self.is_started {
            return;
        }
        self.registered_features.clear();
        self.vector_fft_factory = None;
        self.uniform_partition_convolution_factory = None;
        self.is_started = false;
    }

    /// Return whether a modular feature factory is currently registered.
    pub fn has_registered_feature(&self, feature_name: &str) -> bool {
        self.registered_features
            .iter()
            .any(|f| f.feature_name == feature_name)
    }
}
