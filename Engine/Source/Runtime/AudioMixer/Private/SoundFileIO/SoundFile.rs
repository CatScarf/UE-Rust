use crate::sound_file_io_enums::sound_file_channel_map;
use crate::sound_file_io_enums::sound_file_error;
use crate::sound_file_io_enums::sound_file_seek_mode;
use crate::sound_file_io_enums::sound_file_state;
use std::sync::Arc;

/// Frame and sample count used by sound file APIs.
pub type SoundFileCount = i64;

/// Description of a sound file's audio format and storage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSoundFileDescription {
    pub num_frames: i64,
    pub sample_rate: i32,
    pub num_channels: i32,
    pub format_flags: i32,
    pub num_sections: i32,
    pub b_is_seekable: i32,
}

/// Target format used when converting or encoding a sound file.
#[derive(Clone, Debug, PartialEq)]
pub struct FSoundFileConvertFormat {
    pub format: i32,
    pub sample_rate: u32,
    pub encoding_quality: f64,
    pub b_perform_peak_normalization: bool,
}

impl FSoundFileConvertFormat {
    /// Create the engine default PCM16 output format.
    pub fn create_default() -> Self {
        Self {
            format: crate::sound_file_io_enums::sound_file_format::WAV
                | crate::sound_file_io_enums::sound_file_format::PCM_SIGNED_16,
            sample_rate: 48000,
            encoding_quality: 1.0,
            b_perform_peak_normalization: false,
        }
    }
}

/// Optional chunk description used by readers and writers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FSoundFileChunkInfo {
    pub chunk_id: [u8; 64],
    pub chunk_id_size: u32,
    pub data_length: u32,
}

impl Default for FSoundFileChunkInfo {
    /// Create an empty chunk description.
    fn default() -> Self {
        Self {
            chunk_id: [0; 64],
            chunk_id_size: 0,
            data_length: 0,
        }
    }
}

/// Single cue point stored in a sound file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FSoundFileCuePoint {
    pub cue_id: i32,
    pub position: u32,
    pub chunk_id: i32,
    pub chunk_start: i32,
    pub block_start: i32,
    pub sample_offset: u32,
    pub name: [u8; 256],
}

impl Default for FSoundFileCuePoint {
    /// Create a zeroed cue point.
    fn default() -> Self {
        Self {
            cue_id: 0,
            position: 0,
            chunk_id: 0,
            chunk_start: 0,
            block_start: 0,
            sample_offset: 0,
            name: [0; 256],
        }
    }
}

/// Fixed-size cue point table stored in a sound file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FSoundFileCues {
    pub cue_count: u32,
    pub cue_points: [FSoundFileCuePoint; 100],
}

impl Default for FSoundFileCues {
    /// Create an empty cue point table.
    fn default() -> Self {
        Self {
            cue_count: 0,
            cue_points: std::array::from_fn(|_| FSoundFileCuePoint::default()),
        }
    }
}

/// RIFF cue chunk header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRiffCueChunk {
    pub chunk_id: u32,
    pub chunk_data_size: u32,
    pub num_cue_points: u32,
}

/// RIFF cue point entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRiffCuePointChunk {
    pub cue_id: u32,
    pub position: u32,
    pub data_chunk_id: u32,
    pub chunk_start: u32,
    pub block_start: u32,
    pub sample_offset: u32,
}

/// RIFF sample chunk header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRiffSampleChunk {
    pub chunk_id: u32,
    pub chunk_data_size: u32,
    pub manufacturer_code: u32,
    pub product: u32,
    pub sample_period: u32,
    pub midi_unity_note: u32,
    pub midi_pitch_fraction: u32,
    pub smpte_format: u32,
    pub smpte_offset: u32,
    pub num_sample_loops: u32,
    pub num_sample_data_bytes: u32,
}

/// RIFF sample loop entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRiffSampleLoopChunk {
    pub loop_id: u32,
    pub loop_type: u32,
    pub start_frame: u32,
    pub end_frame: u32,
    pub fraction: u32,
    pub num_play_times: u32,
}

/// RIFF list chunk header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRiffListChunk {
    pub chunk_id: u32,
    pub chunk_data_size: u32,
    pub type_id: u32,
}

/// RIFF label chunk header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FRiffLabelChunk {
    pub chunk_id: u32,
    pub chunk_data_size: u32,
    pub cue_point_id: u32,
}

/// Optional chunk with owned payload storage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSoundFileChunkInfoWrapper {
    chunk_info: FSoundFileChunkInfo,
    chunk_data: Vec<u8>,
}

impl FSoundFileChunkInfoWrapper {
    /// Allocate chunk payload storage when the description requests it.
    pub fn allocate_chunk_data(&mut self) {
        if self.chunk_info.data_length > 0 && self.chunk_data.is_empty() {
            self.chunk_data
                .resize(self.chunk_info.data_length as usize, 0);
        }
    }

    /// Return the chunk description.
    pub fn get_ptr(&self) -> &FSoundFileChunkInfo {
        &self.chunk_info
    }

    /// Return the mutable chunk description.
    pub fn get_ptr_mut(&mut self) -> &mut FSoundFileChunkInfo {
        &mut self.chunk_info
    }

    /// Return the chunk payload.
    pub fn get_chunk_data(&self) -> &[u8] {
        &self.chunk_data
    }

    /// Return the mutable chunk payload.
    pub fn get_chunk_data_mut(&mut self) -> &mut Vec<u8> {
        &mut self.chunk_data
    }
}

/// Array of optional chunk wrappers.
pub type FSoundFileChunkArray = Vec<FSoundFileChunkInfoWrapper>;

/// Metadata interface implemented by sound file handles.
pub trait ISoundFile {
    /// Read the current sound file state.
    fn get_state(&self, out_state: &mut sound_file_state::Type) -> sound_file_error::Type;
    /// Return the last sound file error.
    fn get_error(&self) -> sound_file_error::Type;
    /// Read the sound file identifier.
    fn get_id(&self, out_id: &mut u32) -> sound_file_error::Type;
    /// Read the sound file path.
    fn get_path(&self, out_path: &mut String) -> sound_file_error::Type;
    /// Read the buffer or stream payload.
    fn get_bulk_data(&self, out_data: &mut Option<Vec<u8>>) -> sound_file_error::Type;
    /// Read the payload byte size.
    fn get_data_size(&self, out_data_size: &mut i32) -> sound_file_error::Type;
    /// Read the sound file description.
    fn get_description(
        &self,
        out_description: &mut FSoundFileDescription,
    ) -> sound_file_error::Type;
    /// Read the channel map.
    fn get_channel_map(
        &self,
        out_channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> sound_file_error::Type;
    /// Read whether the sound file is streamed.
    fn is_streamed(&self, out_is_streamed: &mut bool) -> sound_file_error::Type;
}

/// Decoder interface for sound files.
pub trait ISoundFileReader {
    /// Initialize from a sound file handle.
    fn init(
        &mut self,
        in_sound_file: Option<Arc<dyn ISoundFile>>,
        b_is_streamed: bool,
    ) -> sound_file_error::Type;
    /// Initialize from in-memory sound file bytes.
    fn init_from_data(&mut self, in_data: &[u8]) -> sound_file_error::Type;
    /// Release reader resources.
    fn release(&mut self) -> sound_file_error::Type;
    /// Seek by frame count and return the resulting offset.
    fn seek_frames(
        &mut self,
        offset: SoundFileCount,
        seek_mode: sound_file_seek_mode::Type,
        out_offset: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Read float frames and return the frame count read.
    fn read_frames_f32(
        &mut self,
        data: &mut [f32],
        num_frames: SoundFileCount,
        out_num_frames_read: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Read double frames and return the frame count read.
    fn read_frames_f64(
        &mut self,
        data: &mut [f64],
        num_frames: SoundFileCount,
        out_num_frames_read: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Read float samples and return the sample count read.
    fn read_samples_f32(
        &mut self,
        data: &mut [f32],
        num_samples: SoundFileCount,
        out_num_samples_read: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Read double samples and return the sample count read.
    fn read_samples_f64(
        &mut self,
        data: &mut [f64],
        num_samples: SoundFileCount,
        out_num_samples_read: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Read the description and channel map.
    fn get_description(
        &mut self,
        output_description: &mut FSoundFileDescription,
        out_channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> sound_file_error::Type;
    /// Read optional chunks while skipping requested chunk identifiers.
    fn get_optional_chunks(
        &mut self,
        out_chunk_info_array: &mut FSoundFileChunkArray,
        chunk_ids_to_skip: &[u32],
    ) -> sound_file_error::Type;
}

/// Encoder interface for sound files.
pub trait ISoundFileWriter {
    /// Initialize the writer with format, channel and quality metadata.
    fn init(
        &mut self,
        file_description: &FSoundFileDescription,
        channel_map: &[sound_file_channel_map::Type],
        encoding_quality: f64,
    ) -> sound_file_error::Type;
    /// Release writer resources.
    fn release(&mut self) -> sound_file_error::Type;
    /// Seek by frame count and return the resulting offset.
    fn seek_frames(
        &mut self,
        offset: SoundFileCount,
        seek_mode: sound_file_seek_mode::Type,
        out_offset: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Write float frames and return the frame count written.
    fn write_frames_f32(
        &mut self,
        data: &[f32],
        num_frames: SoundFileCount,
        out_num_frames_written: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Write double frames and return the frame count written.
    fn write_frames_f64(
        &mut self,
        data: &[f64],
        num_frames: SoundFileCount,
        out_num_frames_written: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Write float samples and return the sample count written.
    fn write_samples_f32(
        &mut self,
        data: &[f32],
        num_samples: SoundFileCount,
        out_num_samples_written: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Write double samples and return the sample count written.
    fn write_samples_f64(
        &mut self,
        data: &[f64],
        num_samples: SoundFileCount,
        out_num_samples_written: &mut SoundFileCount,
    ) -> sound_file_error::Type;
    /// Read the encoded payload.
    fn get_data(&mut self, out_data: &mut Option<Vec<u8>>) -> sound_file_error::Type;
    /// Write optional chunks.
    fn write_optional_chunks(
        &mut self,
        chunk_info_array: &FSoundFileChunkArray,
    ) -> sound_file_error::Type;
    /// Write a raw byte-array chunk.
    fn write_byte_array_chunk(
        &mut self,
        in_sound_file_chunk: &mut Vec<u8>,
    ) -> sound_file_error::Type;
    /// Write cue metadata.
    fn write_cue_command_data(
        &mut self,
        in_sound_file_data: &mut FSoundFileCues,
    ) -> sound_file_error::Type;
}
