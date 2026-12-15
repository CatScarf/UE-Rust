use crate::integration::sim_oracle;
use niagara::curl_noise::FNiagaraDataInterfaceCurlNoise;
use niagara::simplex_noise::{jacobian_simplex_alu, simplex_noise_offset_from_seed};
use niagara::vector_vm::FVectorVMRandomStream;

/// Build the white-box Niagara values compared against the external oracle.
fn whitebox_entries() -> Vec<(&'static str, Vec<u32>)> {
    let offset = simplex_noise_offset_from_seed(0);
    let offset_words = offset.iter().map(|value| value.to_bits()).collect();
    let jacobian = jacobian_simplex_alu([0.37, 0.11, 0.73]);
    let mut jacobian_words = Vec::with_capacity(12);
    for row in 0..3 {
        for column in 0..4 {
            jacobian_words.push(jacobian.element(row, column).to_bits());
        }
    }
    let mut curl_noise = FNiagaraDataInterfaceCurlNoise::new();
    curl_noise.set_seed(7);
    let sample = curl_noise.sample_field([0.37, 0.11, 0.73]);
    let sample_words = sample.iter().map(|value| value.to_bits()).collect();
    let mut stream = FVectorVMRandomStream::new(1234);
    let stream_words = (0..4).map(|_| stream.get_fraction().to_bits()).collect();
    vec![
        ("simplex_offset_seed0", offset_words),
        ("jacobian_point_037_011_073", jacobian_words),
        ("curl_noise_seed7_point_037_011_073", sample_words),
        ("random_stream_1234", stream_words),
    ]
}

/// Compare Niagara white-box state with the optional UE6 oracle snapshot.
pub fn run() -> Result<(), String> {
    sim_oracle::check_entries("niagara_whitebox.txt", &whitebox_entries())
}
