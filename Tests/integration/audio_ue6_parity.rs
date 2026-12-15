use crate::integration::sim_oracle;
use niagara::vector_vm::FVectorVMRandomStream;
use signal_processing::sample_rate_converter::FSampleRateConverter;

/// Build the white-box audio values compared against the external oracle.
fn whitebox_entries() -> Vec<(&'static str, Vec<u32>)> {
    let mut converter = FSampleRateConverter::new();
    converter.init(2.0, 1);
    let mut ratio_two = Vec::new();
    converter.process_full_buffer_f32(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0], &mut ratio_two);
    let ratio_two_words = ratio_two.iter().map(|value| value.to_bits()).collect();

    let mut converter = FSampleRateConverter::new();
    converter.init(0.5, 1);
    let mut ratio_half = Vec::new();
    converter.process_full_buffer_f32(&[0.0, 1.0, 2.0, 3.0], &mut ratio_half);
    let ratio_half_words = ratio_half.iter().map(|value| value.to_bits()).collect();

    let mut converter = FSampleRateConverter::new();
    converter.init(1.0, 1);
    let mut pcm = Vec::new();
    converter.process_full_buffer_i16(&[0, 32767, -32768, 16384], &mut pcm);
    let pcm_words = pcm.iter().map(|value| value.to_bits()).collect();

    let mut stream = FVectorVMRandomStream::new(5678);
    let random_words = (0..4).map(|_| stream.get_fraction().to_bits()).collect();
    vec![
        ("sample_rate_ratio2_output", ratio_two_words),
        ("sample_rate_ratio0_5_output", ratio_half_words),
        ("sample_rate_i16_ratio1_output", pcm_words),
        ("random_stream_5678", random_words),
    ]
}

/// Compare audio white-box state with the optional UE6 oracle snapshot.
pub fn run() -> Result<(), String> {
    sim_oracle::check_entries("audio_whitebox.txt", &whitebox_entries())
}
