use std::collections::VecDeque;
use windows::Win32::{
    Media::Audio::{AudioCategory_GameMedia, WAVEFORMATEX, XAudio2 as xa},
    System::Com,
};

#[path = "AudioMixerPlatformXAudio2Stream.rs"]
mod stream;
pub use stream::FAudioMixerStream;

struct FApartment;

impl FApartment {
    /// Initialize COM on the owning audio thread before resolving the default output endpoint.
    fn new() -> Result<Self, String> {
        #[allow(unsafe_code)]
        // SAFETY: The audio worker owns its apartment and balances every successful initialization.
        unsafe { Com::CoInitializeEx(None, Com::COINIT_MULTITHREADED) }
            .ok()
            .map_err(|e| format!("Initialize audio COM: {e}"))?;
        Ok(Self)
    }
}

impl Drop for FApartment {
    /// Release the apartment only after the final XAudio2 object is gone.
    fn drop(&mut self) {
        #[allow(unsafe_code)]
        // SAFETY: Construction succeeded on this worker and no device object leaves this thread.
        unsafe {
            Com::CoUninitialize()
        }
    }
}

struct FMixerPlatformXAudio2 {
    system: xa::IXAudio2,
    master: Option<xa::IXAudio2MasteringVoice>,
    source: Option<xa::IXAudio2SourceVoice>,
    pending: VecDeque<Box<[[f32; 2]]>>,
    free: Vec<Box<[[f32; 2]]>>,
    _apartment: FApartment,
}

const RATE: u32 = 48000;
const BLOCK: usize = 512;
const QUEUE: usize = 3;

impl FMixerPlatformXAudio2 {
    /// Open a stereo floating-point stream with conversion to the endpoint left to the master.
    fn open(volume: f32) -> Result<Self, String> {
        let apartment = FApartment::new().map_err(|e| format!("Open audio thread: {e}"))?;
        let mut engine = None;
        #[allow(unsafe_code)]
        // SAFETY: The writable interface slot is initialized by the Windows XAudio2 runtime.
        unsafe {
            xa::XAudio2CreateWithVersionInfo(
                &mut engine,
                0,
                xa::XAUDIO2_USE_DEFAULT_PROCESSOR,
                0x0a000000,
            )
        }
        .map_err(|e| format!("Create XAudio2: {e}"))?;
        let mut device = Self {
            system: engine.ok_or("No XAudio2 interface")?,
            master: None,
            source: None,
            pending: VecDeque::with_capacity(QUEUE),
            free: (0..QUEUE)
                .map(|_| vec![[0.; 2]; BLOCK].into_boxed_slice())
                .collect(),
            _apartment: apartment,
        };
        device
            .create_voices(volume)
            .map_err(|e| format!("Create mixer voices: {e}"))?;
        Ok(device)
    }

    /// Bind the application mix to a dedicated source without changing system volume.
    fn create_voices(&mut self, volume: f32) -> Result<(), String> {
        let format = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The system owns both voices, copies the waveform description and uses no callbacks.
        unsafe {
            self.system
                .CreateMasteringVoice(
                    &mut self.master,
                    0,
                    0,
                    0,
                    None,
                    None,
                    AudioCategory_GameMedia,
                )
                .map_err(|e| format!("Open default XAudio2 endpoint: {e}"))?;
            self.system
                .CreateSourceVoice(
                    &mut self.source,
                    &format,
                    xa::XAUDIO2_VOICE_NOPITCH,
                    1.,
                    None,
                    None,
                    None,
                )
                .map_err(|e| format!("Open floating-point source: {e}"))?;
            let voice = self.source.as_ref().ok_or("Missing XAudio2 source")?;
            voice
                .SetVolume(volume, 0)
                .map_err(|e| format!("Set source gain: {e}"))?;
            self.system
                .StartEngine()
                .map_err(|e| format!("Start audio processing: {e}"))?;
            voice
                .Start(0, 0)
                .map_err(|e| format!("Start stereo voice: {e}"))?;
        }
        Ok(())
    }

    /// Recycle only completed FIFO buffers and keep samples pinned during asynchronous playback.
    fn reclaim(&mut self) -> Result<u64, String> {
        let voice = self.source.as_ref().ok_or("No active XAudio2 voice")?;
        let mut state = xa::XAUDIO2_VOICE_STATE::default();
        #[allow(unsafe_code)]
        // SAFETY: Voice destruction is confined to this thread and the state slot is valid.
        unsafe {
            voice.GetState(&mut state, 0)
        }
        let queued = state.BuffersQueued as usize;
        if queued > self.pending.len() {
            return Err("Invalid XAudio2 queue depth".into());
        }
        while self.pending.len() > queued {
            self.free.push(
                self.pending
                    .pop_front()
                    .ok_or("Missing submitted audio block")?,
            );
        }
        Ok(state.SamplesPlayed)
    }

    /// Submit an immutable PCM allocation and retain it until the voice reports completion.
    fn submit(&mut self, block: Box<[[f32; 2]]>, frames: usize, last: bool) -> Result<(), String> {
        let voice = self.source.as_ref().ok_or("Missing output voice")?;
        let valid = block.get(..frames).ok_or("Invalid mixer frame count")?;
        let desc = xa::XAUDIO2_BUFFER {
            Flags: if last { xa::XAUDIO2_END_OF_STREAM } else { 0 },
            AudioBytes: u32::try_from(std::mem::size_of_val(valid))
                .map_err(|e| format!("PCM size: {e}"))?,
            pAudioData: block.as_ptr().cast(),
            ..Default::default()
        };
        self.pending.push_back(block);
        #[allow(unsafe_code)]
        // SAFETY: XAudio2 copies the descriptor and the backing allocation stays in the pending queue.
        unsafe { voice.SubmitSourceBuffer(&desc, None) }
            .map_err(|e| format!("Submit stereo block: {e}"))
    }
}

impl Drop for FMixerPlatformXAudio2 {
    /// Synchronize outstanding reads before freeing buffers, mastering voice and COM resources.
    fn drop(&mut self) {
        #[allow(unsafe_code)]
        // SAFETY: Only the worker can reach these handles and each voice is destroyed once.
        unsafe {
            if let Some(voice) = self.source.take() {
                voice.DestroyVoice()
            }
            if let Some(master) = self.master.take() {
                master.DestroyVoice()
            }
            self.system.StopEngine();
        }
    }
}
