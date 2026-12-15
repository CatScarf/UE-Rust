use crate::i_audio_encoder::{FSoundQualityInfo, IAudioEncoder};
use crate::wav_encoder::FWavEncoder;
use std::fs::File;
use std::io::Write;

/// Streaming audio file writer backed by an audio encoder.
pub struct FAudioFileWriter {
    quality_info: FSoundQualityInfo,
    data_buffer: Vec<u8>,
    encoder: Option<Box<dyn IAudioEncoder>>,
    file_handle: Option<File>,
    finalized: bool,
}

impl FAudioFileWriter {
    /// Create a writer for the requested path and sound quality metadata.
    pub fn new(in_path: &str, in_info: &FSoundQualityInfo) -> Self {
        let encoder = Self::get_new_encoder_for_file(in_path, in_info);
        let file_handle = File::create(in_path).ok();
        Self {
            quality_info: in_info.clone(),
            data_buffer: Vec::new(),
            encoder,
            file_handle,
            finalized: false,
        }
    }

    /// Copy the writer's quality metadata into the output structure.
    pub fn get_file_info(&self, out_info: &mut FSoundQualityInfo) {
        *out_info = self.quality_info.clone();
    }

    /// Push floating-point audio and optionally encode and flush immediately.
    pub fn push_audio(
        &mut self,
        in_audio: &[f32],
        num_samples: i32,
        b_encode_if_possible: bool,
    ) -> bool {
        if self.file_handle.is_none() {
            return false;
        }
        let Some(encoder) = self.encoder.as_mut() else {
            return false;
        };
        let success = encoder.push_audio(in_audio, num_samples, b_encode_if_possible);
        if b_encode_if_possible && success {
            self.flush_encoder_to_file(4096)
        } else {
            success
        }
    }

    /// Encode an available chunk and flush compressed bytes to disk.
    pub fn encode_if_possible(&mut self) -> bool {
        if self.file_handle.is_none() {
            return false;
        }
        let Some(encoder) = self.encoder.as_mut() else {
            return false;
        };
        if encoder.encode_if_possible() {
            self.flush_encoder_to_file(4096)
        } else {
            false
        }
    }

    /// Finalize the encoder and flush remaining bytes to the file.
    pub fn finalize(&mut self) -> bool {
        if self.finalized {
            return true;
        }
        self.finalized = true;
        let Some(encoder) = self.encoder.as_mut() else {
            return false;
        };
        let data_buffer_size = encoder.finalize() as i32;
        self.flush_encoder_to_file(data_buffer_size)
    }

    /// Resolve the extension after the final period in a path.
    fn get_extension_for_file(in_path: &str) -> String {
        match in_path.rfind('.') {
            Some(index) => in_path[index + 1..].to_string(),
            None => String::new(),
        }
    }

    /// Create an encoder matching the file extension.
    fn get_new_encoder_for_file(
        in_path: &str,
        in_info: &FSoundQualityInfo,
    ) -> Option<Box<dyn IAudioEncoder>> {
        let extension = Self::get_extension_for_file(in_path).to_ascii_lowercase();
        if extension == "wav" {
            Some(Box::new(FWavEncoder::new(in_info, 4096)))
        } else {
            None
        }
    }

    /// Pop compressed data and write it to the open file until drained.
    fn flush_encoder_to_file(&mut self, data_buffer_size: i32) -> bool {
        if data_buffer_size <= 0 {
            return true;
        }
        let Some(file) = self.file_handle.as_mut() else {
            return false;
        };
        let Some(encoder) = self.encoder.as_mut() else {
            return false;
        };
        loop {
            self.data_buffer.clear();
            self.data_buffer.resize(data_buffer_size as usize, 0);
            let bytes_to_write = encoder.pop_data(&mut self.data_buffer);
            if bytes_to_write <= 0 {
                break;
            }
            if file
                .write_all(&self.data_buffer[..bytes_to_write as usize])
                .is_err()
            {
                return false;
            }
            if bytes_to_write != data_buffer_size {
                break;
            }
        }
        true
    }
}

impl Drop for FAudioFileWriter {
    /// Finalize the encoder and close the output file.
    fn drop(&mut self) {
        let _ = self.finalize();
    }
}
