use crate::circular_audio_buffer::TCircularAudioBuffer;

/// A deinterleaved multichannel audio buffer.
pub type FMultichannelBuffer = Vec<Vec<f32>>;

/// A deinterleaved multichannel audio view.
pub type FMultichannelBufferView<'a> = Vec<&'a mut [f32]>;

/// A deinterleaved multichannel circular audio buffer.
pub type FMultichannelCircularBuffer = Vec<TCircularAudioBuffer<f32>>;

/// Shared frame-count query implemented by multichannel buffer forms.
pub trait FMultichannelBufferFrames {
    /// Return the frame count common to every channel.
    fn get_num_frames(&self) -> i32;
}

impl FMultichannelBufferFrames for Vec<Vec<f32>> {
    /// Return the common frame count across all channels.
    fn get_num_frames(&self) -> i32 {
        let Some(first) = self.first() else {
            return 0;
        };
        assert!(
            self.iter().all(|channel| channel.len() == first.len()),
            "Buffers contain inconsistent frame sizes"
        );
        first.len() as i32
    }
}

impl FMultichannelBufferFrames for Vec<TCircularAudioBuffer<f32>> {
    /// Return the common frame count across all circular channels.
    fn get_num_frames(&self) -> i32 {
        let Some(first) = self.first() else {
            return 0;
        };
        let num_frames = first.num();
        assert!(
            self.iter().all(|channel| channel.num() == num_frames),
            "Buffers contain inconsistent frame sizes"
        );
        num_frames as i32
    }
}

impl FMultichannelBufferFrames for Vec<&mut [f32]> {
    /// Return the common frame count across all view channels.
    fn get_num_frames(&self) -> i32 {
        let Some(first) = self.first() else {
            return 0;
        };
        assert!(
            self.iter().all(|channel| channel.len() == first.len()),
            "Buffers contain inconsistent frame sizes"
        );
        first.len() as i32
    }
}

/// Return the frame count of a concrete or viewed multichannel buffer.
pub fn get_multichannel_buffer_num_frames<B: FMultichannelBufferFrames + ?Sized>(
    in_buffer: &B,
) -> i32 {
    in_buffer.get_num_frames()
}

/// Set channel and frame counts for a multichannel buffer.
pub fn set_multichannel_buffer_size(
    in_num_channels: i32,
    in_num_frames: i32,
    out_buffer: &mut FMultichannelBuffer,
) {
    let num_channels = in_num_channels.max(0) as usize;
    let num_frames = in_num_frames.max(0) as usize;
    out_buffer.resize_with(num_channels, Vec::new);
    for channel in out_buffer.iter_mut() {
        channel.resize(num_frames, 0.0);
    }
}

/// Set channel and capacity counts for a multichannel circular buffer.
pub fn set_multichannel_circular_buffer_capacity(
    in_num_channels: i32,
    in_num_frames: i32,
    out_buffer: &mut FMultichannelCircularBuffer,
) {
    let num_channels = in_num_channels.max(0) as usize;
    let capacity = in_num_frames.max(0) as u32;
    out_buffer.resize_with(num_channels, TCircularAudioBuffer::default);
    for channel in out_buffer.iter_mut() {
        channel.set_capacity(capacity);
    }
}

/// Set only the frame count for each channel of a multichannel buffer.
pub fn set_multichannel_buffer_size_frames(
    in_num_frames: i32,
    out_buffer: &mut FMultichannelBuffer,
) {
    let num_frames = in_num_frames.max(0) as usize;
    for channel in out_buffer.iter_mut() {
        channel.resize(num_frames, 0.0);
    }
}

/// Create a full mutable view over each channel of a multichannel buffer.
pub fn make_multichannel_buffer_view(buffer: &mut [Vec<f32>]) -> FMultichannelBufferView<'_> {
    buffer
        .iter_mut()
        .map(|channel| channel.as_mut_slice())
        .collect()
}

/// Create a frame-range mutable view over each channel of a multichannel buffer.
pub fn make_multichannel_buffer_view_range<'a>(
    buffer: &'a mut [Vec<f32>],
    in_start_frame_index: i32,
    in_num_frames: i32,
) -> FMultichannelBufferView<'a> {
    let start = in_start_frame_index.max(0) as usize;
    let num_frames = in_num_frames.max(0) as usize;
    let end = start.saturating_add(num_frames);
    buffer
        .iter_mut()
        .filter_map(|channel| channel.get_mut(start..end))
        .collect()
}

/// Slice a multichannel view into a new view over the same channel storage.
pub fn slice_multichannel_buffer_view<'a>(
    view: &'a mut [&'a mut [f32]],
    in_start_frame_index: i32,
    in_num_frames: i32,
) -> FMultichannelBufferView<'a> {
    let start = in_start_frame_index.max(0) as usize;
    let num_frames = in_num_frames.max(0) as usize;
    let end = start.saturating_add(num_frames);
    let mut out_view = Vec::with_capacity(view.len());
    for channel in view.iter_mut() {
        let old = std::mem::take(channel);
        out_view.push(old.get_mut(start..end).unwrap_or(&mut []));
    }
    out_view
}

/// Advance a multichannel view past a number of frames.
pub fn shift_multichannel_buffer_view(in_num_frames: i32, view: &mut [&mut [f32]]) {
    let num_remaining_frames = get_num_frames_slice(view);
    let num_frames_to_shift = in_num_frames.clamp(0, num_remaining_frames);
    let num_frames_to_keep = (num_remaining_frames - num_frames_to_shift) as usize;
    let start = num_frames_to_shift as usize;
    let end = start + num_frames_to_keep;
    for channel in view.iter_mut() {
        let old = std::mem::take(channel);
        *channel = old.get_mut(start..end).unwrap_or(&mut []);
    }
}

/// Return the common frame count for a slice of mutable channel views.
fn get_num_frames_slice(view: &[&mut [f32]]) -> i32 {
    let Some(first) = view.first() else {
        return 0;
    };
    assert!(
        view.iter().all(|channel| channel.len() == first.len()),
        "Buffers contain inconsistent frame sizes"
    );
    first.len() as i32
}
