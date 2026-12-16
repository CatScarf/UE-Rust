use crate::sound_file::{FSoundFileDescription, ISoundFileReader, ISoundFileWriter};
use crate::sound_file_io_enums::{sound_file_channel_map, sound_file_error};
use crate::sound_file_io_manager_impl::FSoundFileIOManagerImpl;
use std::sync::atomic::{AtomicBool, Ordering};

static SOUND_FILE_IO_INITIALIZED: AtomicBool = AtomicBool::new(false);

/// Initialize the sound file IO subsystem matching `Audio::SoundFileIOManagerInit`.
pub fn sound_file_io_manager_init() -> bool {
    SOUND_FILE_IO_INITIALIZED.store(true, Ordering::Release);
    true
}

/// Shut down the sound file IO subsystem matching `Audio::SoundFileIOManagerShutdown`.
pub fn sound_file_io_manager_shutdown() -> bool {
    SOUND_FILE_IO_INITIALIZED.store(false, Ordering::Release);
    true
}

/// Facade for creating sound file readers, writers, and querying file metadata.
#[derive(Default)]
pub struct FSoundFileIOManager {
    inner: FSoundFileIOManagerImpl,
}

impl FSoundFileIOManager {
    /// Construct a sound file IO manager.
    pub fn new() -> Self {
        Self {
            inner: FSoundFileIOManagerImpl::new(),
        }
    }

    /// Create a reader for disk or handle-backed sound files.
    pub fn create_sound_file_reader(&self) -> Box<dyn ISoundFileReader> {
        self.inner.create_sound_file_reader()
    }

    /// Create a reader for in-memory sound file byte buffers.
    pub fn create_sound_data_reader(&self) -> Box<dyn ISoundFileReader> {
        self.inner.create_sound_data_reader()
    }

    /// Create a writer for encoding sound files.
    pub fn create_sound_file_writer(&self) -> Box<dyn ISoundFileWriter> {
        self.inner.create_sound_file_writer()
    }

    /// Read format description and channel map from a sound file path.
    pub fn get_sound_file_description(
        &self,
        file_path: &str,
        output_description: &mut FSoundFileDescription,
        out_channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> bool {
        self.inner
            .get_sound_file_description(file_path, output_description, out_channel_map)
    }

    /// Read format description from a sound file path without returning a channel map.
    pub fn get_sound_file_description_only(
        &self,
        file_path: &str,
        output_description: &mut FSoundFileDescription,
    ) -> bool {
        let mut ignored = Vec::new();
        self.inner
            .get_sound_file_description(file_path, output_description, &mut ignored)
    }

    /// Map format flags to a canonical file extension.
    pub fn get_file_extension_for_format_flags(
        &self,
        format_flags: i32,
        out_extension: &mut String,
    ) -> bool {
        self.inner
            .get_file_extension_for_format_flags(format_flags, out_extension)
    }

    /// Query sound file info from disk path.
    pub fn get_sound_file_info_from_path(
        &self,
        file_path: &str,
        description: &mut FSoundFileDescription,
        channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> sound_file_error::Type {
        self.inner
            .get_sound_file_info_from_path(file_path, description, channel_map)
    }

    /// Load sound file metadata and raw bytes from disk path.
    pub fn load_sound_file_from_path(
        &self,
        file_path: &str,
        description: &mut FSoundFileDescription,
        channel_map: &mut Vec<sound_file_channel_map::Type>,
        bulk_data: &mut Vec<u8>,
    ) -> sound_file_error::Type {
        self.inner
            .load_sound_file_from_path(file_path, description, channel_map, bulk_data)
    }
}
