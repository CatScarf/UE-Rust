use crate::circular_audio_buffer::TCircularAudioBuffer;
use crate::float_array_math::{
    array_fade, array_mix_in, array_mix_in_fade, array_multiply_by_constant_in_place,
};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Shared handle to a patch output.
pub type FPatchOutputStrongPtr = Arc<FPatchOutput>;

static PATCH_ID_COUNTER: AtomicI32 = AtomicI32::new(0);

struct FPatchOutputGain {
    target_gain: f32,
    previous_gain: f32,
}

/// Single-producer, single-consumer audio patch output.
pub struct FPatchOutput {
    internal_buffer: TCircularAudioBuffer<f32>,
    gain: Mutex<FPatchOutputGain>,
    wait_mutex: Mutex<()>,
    samples_pushed_event: Condvar,
    patch_id: i32,
    num_alive_inputs: AtomicI32,
}

impl FPatchOutput {
    /// Create a patch output with the requested capacity and gain.
    pub fn new(in_max_capacity: i32, in_gain: f32) -> Self {
        Self {
            internal_buffer: TCircularAudioBuffer::new(in_max_capacity.max(0) as u32),
            gain: Mutex::new(FPatchOutputGain {
                target_gain: in_gain,
                previous_gain: in_gain,
            }),
            wait_mutex: Mutex::new(()),
            samples_pushed_event: Condvar::new(),
            patch_id: PATCH_ID_COUNTER.fetch_add(1, Ordering::Relaxed),
            num_alive_inputs: AtomicI32::new(0),
        }
    }

    /// Create an unconnected patch output.
    pub fn default_output() -> Self {
        Self {
            internal_buffer: TCircularAudioBuffer::new(0),
            gain: Mutex::new(FPatchOutputGain {
                target_gain: 0.0,
                previous_gain: 0.0,
            }),
            wait_mutex: Mutex::new(()),
            samples_pushed_event: Condvar::new(),
            patch_id: -1,
            num_alive_inputs: AtomicI32::new(0),
        }
    }

    /// Pop audio and apply the current gain ramp.
    pub fn pop_audio(
        &self,
        out_buffer: &mut [f32],
        num_samples: i32,
        b_use_latest_audio: bool,
    ) -> i32 {
        if self.is_input_stale() {
            return -1;
        }
        if b_use_latest_audio && self.internal_buffer.num() > num_samples.max(0) as u32 {
            self.internal_buffer
                .set_num(num_samples.max(0) as u32, false);
        }
        let popped = self
            .internal_buffer
            .pop_slice(&mut out_buffer[..num_samples.max(0) as usize]) as i32;
        let mut gain = self.gain.lock().unwrap_or_else(|p| p.into_inner());
        apply_gain(&mut out_buffer[..popped as usize], &mut gain);
        popped
    }

    /// Return whether all inputs have disconnected.
    pub fn is_input_stale(&self) -> bool {
        self.num_alive_inputs.load(Ordering::Relaxed) == 0
    }

    /// Push audio or silence into the internal buffer.
    pub fn push_audio_to_internal_buffer(
        &self,
        in_buffer: Option<&[f32]>,
        num_samples: i32,
    ) -> i32 {
        let pushed = match in_buffer {
            Some(buffer) => self.internal_buffer.push_slice(buffer),
            None => self.internal_buffer.push_zeros(num_samples.max(0) as u32),
        };
        {
            let _wait_guard = self.wait_mutex.lock().unwrap_or_else(|p| p.into_inner());
            self.samples_pushed_event.notify_all();
        }
        pushed as i32
    }

    /// Discard all buffered audio.
    pub fn empty_internal_buffer(&self) {
        self.internal_buffer.empty();
    }

    /// Mix buffered audio into an output buffer.
    pub fn mix_in_audio(
        &self,
        out_buffer: &mut [f32],
        num_samples: i32,
        b_use_latest_audio: bool,
    ) -> i32 {
        if self.is_input_stale() {
            return -1;
        }
        let count = num_samples.max(0) as usize;
        let mut mixing = vec![0.0f32; count];
        let popped = if b_use_latest_audio && self.internal_buffer.num() > count as u32 {
            self.internal_buffer.set_num(count as u32, false);
            self.internal_buffer.peek_slice(&mut mixing) as i32
        } else {
            self.internal_buffer.pop_slice(&mut mixing) as i32
        };
        let mut gain = self.gain.lock().unwrap_or_else(|p| p.into_inner());
        if (gain.target_gain - gain.previous_gain).abs() <= f32::EPSILON {
            array_mix_in(
                &mixing[..popped as usize],
                &mut out_buffer[..popped as usize],
                gain.previous_gain,
            );
        } else {
            array_mix_in_fade(
                &mixing[..popped as usize],
                &mut out_buffer[..popped as usize],
                gain.previous_gain,
                gain.target_gain,
            );
            gain.previous_gain = gain.target_gain;
        }
        popped
    }

    /// Return the number of buffered samples.
    pub fn get_num_samples_available(&self) -> i32 {
        self.internal_buffer.num() as i32
    }

    /// Return the remaining capacity.
    pub fn get_num_samples_overhead(&self) -> i32 {
        self.internal_buffer.remainder() as i32
    }

    /// Wait until enough samples are buffered or the input becomes stale.
    pub fn wait_until_num_samples_available(
        &self,
        in_num_samples_to_wait_for: i32,
        timeout_milliseconds: u32,
    ) -> bool {
        if self.is_input_stale() || self.get_num_samples_available() >= in_num_samples_to_wait_for {
            return true;
        }
        if timeout_milliseconds == 0
            || self.internal_buffer.get_capacity() < in_num_samples_to_wait_for.max(0) as u32
        {
            return false;
        }
        let deadline = Instant::now() + Duration::from_millis(timeout_milliseconds as u64);
        let mut guard = self.wait_mutex.lock().unwrap_or_else(|p| p.into_inner());
        while !self.is_input_stale()
            && self.get_num_samples_available() < in_num_samples_to_wait_for
        {
            if timeout_milliseconds == u32::MAX {
                guard = self
                    .samples_pushed_event
                    .wait(guard)
                    .unwrap_or_else(|p| p.into_inner());
                continue;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (next_guard, wait_result) = self
                .samples_pushed_event
                .wait_timeout(guard, deadline - now)
                .unwrap_or_else(|p| p.into_inner());
            guard = next_guard;
            if wait_result.timed_out() && Instant::now() >= deadline {
                break;
            }
        }
        self.is_input_stale() || self.get_num_samples_available() >= in_num_samples_to_wait_for
    }

    /// Return the gain target.
    fn set_target_gain(&self, in_gain: f32) {
        let mut gain = self.gain.lock().unwrap_or_else(|p| p.into_inner());
        gain.target_gain = in_gain;
    }
}

/// Apply the gain ramp to one popped buffer.
fn apply_gain(buffer: &mut [f32], gain: &mut FPatchOutputGain) {
    if buffer.is_empty() {
        return;
    }
    if (gain.target_gain - gain.previous_gain).abs() <= f32::EPSILON {
        array_multiply_by_constant_in_place(buffer, gain.previous_gain);
    } else {
        let mut faded = vec![0.0f32; buffer.len()];
        array_fade(buffer, gain.previous_gain, gain.target_gain, &mut faded);
        buffer.copy_from_slice(&faded);
        gain.previous_gain = gain.target_gain;
    }
}

/// Handle used by one producer to push audio into an output.
pub struct FPatchInput {
    output_handle: Option<FPatchOutputStrongPtr>,
    push_calls_counter: i32,
}

impl FPatchInput {
    /// Connect a new input to an output.
    pub fn new(in_output: Option<FPatchOutputStrongPtr>) -> Self {
        if let Some(output) = in_output.as_ref() {
            output.num_alive_inputs.fetch_add(1, Ordering::Relaxed);
        }
        Self {
            output_handle: in_output,
            push_calls_counter: 0,
        }
    }

    /// Push audio into the connected output.
    pub fn push_audio(&mut self, in_buffer: Option<&[f32]>, num_samples: i32) -> i32 {
        let Some(output) = self.output_handle.clone() else {
            return -1;
        };
        let mut samples_pushed = output.push_audio_to_internal_buffer(in_buffer, num_samples);
        self.push_calls_counter = (self.push_calls_counter + 1) % 256;
        if (self.push_calls_counter == 0 || samples_pushed == 0) && Arc::strong_count(&output) == 2
        {
            self.output_handle = None;
            samples_pushed = -1;
        }
        samples_pushed
    }

    /// Clear buffered audio.
    pub fn clear_audio(&mut self) {
        if let Some(output) = self.output_handle.as_ref() {
            output.empty_internal_buffer();
        }
    }

    /// Return the number of buffered samples.
    pub fn get_num_samples_available(&self) -> i32 {
        self.output_handle
            .as_ref()
            .map(|output| output.get_num_samples_available())
            .unwrap_or(0)
    }

    /// Return the remaining capacity.
    pub fn get_num_samples_overhead(&self) -> i32 {
        self.output_handle
            .as_ref()
            .map(|output| output.get_num_samples_overhead())
            .unwrap_or(0)
    }

    /// Set the output gain target.
    pub fn set_gain(&mut self, in_gain: f32) {
        if let Some(output) = self.output_handle.as_ref() {
            output.set_target_gain(in_gain);
        }
    }

    /// Return whether the output is connected and still referenced.
    pub fn is_output_still_active(&self) -> bool {
        self.output_handle
            .as_ref()
            .is_some_and(|output| Arc::strong_count(output) > 1)
    }

    /// Return whether this input has a connection.
    pub fn is_valid(&self) -> bool {
        self.output_handle.is_some()
    }

    /// Disconnect from the output.
    pub fn reset(&mut self) {
        if let Some(output) = self.output_handle.take() {
            output.num_alive_inputs.fetch_sub(1, Ordering::Relaxed);
            let _wait_guard = output.wait_mutex.lock().unwrap_or_else(|p| p.into_inner());
            output.samples_pushed_event.notify_all();
        }
    }

    /// Return the connected output for mixer and splitter internals.
    fn output_handle(&self) -> Option<&FPatchOutputStrongPtr> {
        self.output_handle.as_ref()
    }
}

impl Clone for FPatchInput {
    /// Clone the input and retain a reference to the same output.
    fn clone(&self) -> Self {
        Self::new(self.output_handle.clone())
    }
}

impl Default for FPatchInput {
    /// Create a disconnected input.
    fn default() -> Self {
        Self {
            output_handle: None,
            push_calls_counter: 0,
        }
    }
}

impl Drop for FPatchInput {
    /// Disconnect on drop.
    fn drop(&mut self) {
        self.reset();
    }
}

/// Mixes multiple patch inputs into one output.
#[derive(Default)]
pub struct FPatchMixer {
    pending_new_inputs: Mutex<Vec<FPatchOutputStrongPtr>>,
    disconnected_inputs: Mutex<Vec<i32>>,
    current_inputs: Mutex<Vec<FPatchOutputStrongPtr>>,
}

impl FPatchMixer {
    /// Create an empty patch mixer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a new input connected to a newly allocated output.
    pub fn add_new_input(&self, in_max_latency_in_samples: i32, in_gain: f32) -> FPatchInput {
        let output = Arc::new(FPatchOutput::new(in_max_latency_in_samples, in_gain));
        let input = FPatchInput::new(Some(Arc::clone(&output)));
        self.pending_new_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(output);
        input
    }

    /// Add an existing input to the mixer.
    pub fn add_new_input_handle(&self, in_patch_input: &FPatchInput) {
        if let Some(output) = in_patch_input.output_handle() {
            self.pending_new_inputs
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(Arc::clone(output));
        }
    }

    /// Mark an input for removal on the next mix.
    pub fn remove_patch(&self, in_patch_input: &FPatchInput) {
        if let Some(output) = in_patch_input.output_handle() {
            self.disconnected_inputs
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(output.patch_id);
        }
    }

    /// Mix all inputs into the output buffer.
    pub fn pop_audio(
        &self,
        out_buffer: &mut [f32],
        out_num_samples: i32,
        b_use_latest_audio: bool,
    ) -> i32 {
        out_buffer.fill(0.0);
        let mut current = self
            .current_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.clean_up_disconnected_patches(&mut current);
        self.connect_new_patches(&mut current);
        let mut max_popped = 0;
        for output in current.iter() {
            let popped = output.mix_in_audio(
                &mut out_buffer[..out_num_samples.max(0) as usize],
                out_num_samples,
                b_use_latest_audio,
            );
            max_popped = max_popped.max(popped);
        }
        max_popped
    }

    /// Return the number of connected inputs.
    pub fn num(&self) -> i32 {
        let mut current = self
            .current_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.clean_up_disconnected_patches(&mut current);
        self.connect_new_patches(&mut current);
        current.len() as i32
    }

    /// Return the smallest buffered sample count among connected inputs.
    pub fn max_number_of_samples_that_can_be_popped(&self) -> i32 {
        let mut current = self
            .current_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.clean_up_disconnected_patches(&mut current);
        self.connect_new_patches(&mut current);
        if current.is_empty() {
            return -1;
        }
        current
            .iter()
            .map(|output| output.get_num_samples_available())
            .min()
            .unwrap_or(0)
    }

    /// Wait until every connected input has enough samples.
    pub fn wait_until_num_samples_available(
        &self,
        num_samples: i32,
        timeout_milliseconds: u32,
    ) -> bool {
        let deadline = Instant::now() + Duration::from_millis(timeout_milliseconds as u64);
        let current = self
            .current_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if current.is_empty() {
            return true;
        }
        for output in current.iter() {
            let remaining = if timeout_milliseconds == u32::MAX {
                u32::MAX
            } else {
                deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u32
            };
            if !output.wait_until_num_samples_available(num_samples, remaining)
                && timeout_milliseconds != u32::MAX
            {
                return false;
            }
        }
        true
    }

    /// Disconnect every input.
    pub fn disconnect_all_inputs(&self) {
        self.current_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }

    /// Move pending inputs into the connected list.
    fn connect_new_patches(&self, current: &mut Vec<FPatchOutputStrongPtr>) {
        let mut pending = self
            .pending_new_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        current.append(&mut pending);
    }

    /// Remove stale and explicitly disconnected inputs.
    fn clean_up_disconnected_patches(&self, current: &mut Vec<FPatchOutputStrongPtr>) {
        let mut disconnected = self
            .disconnected_inputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        for output in current.iter() {
            if output.is_input_stale() {
                disconnected.push(output.patch_id);
            }
        }
        for patch_id in disconnected.iter() {
            if let Some(index) = current
                .iter()
                .position(|output| output.patch_id == *patch_id)
            {
                current.swap_remove(index);
            }
        }
        disconnected.clear();
    }
}

/// Copies one input stream to multiple patch outputs.
#[derive(Default)]
pub struct FPatchSplitter {
    pending_outputs: Mutex<Vec<FPatchOutputStrongPtr>>,
    connected_outputs: Mutex<Vec<FPatchInput>>,
}

impl FPatchSplitter {
    /// Create an empty splitter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a new output with the requested latency and gain.
    pub fn add_new_patch(
        &self,
        max_latency_in_samples: i32,
        in_gain: f32,
    ) -> FPatchOutputStrongPtr {
        let output = Arc::new(FPatchOutput::new(max_latency_in_samples * 2, in_gain));
        self.pending_outputs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(Arc::clone(&output));
        output
    }

    /// Add an existing output to the splitter.
    pub fn add_new_patch_handle(&self, in_patch_output: &FPatchOutputStrongPtr) {
        self.pending_outputs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(Arc::clone(in_patch_output));
    }

    /// Return the number of connected outputs.
    pub fn num(&self) -> i32 {
        let mut connected = self
            .connected_outputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.add_pending_patches(&mut connected);
        connected.len() as i32
    }

    /// Return the minimum remaining capacity of connected outputs.
    pub fn max_number_of_samples_that_can_be_pushed(&self) -> i32 {
        let mut connected = self
            .connected_outputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.add_pending_patches(&mut connected);
        if connected.is_empty() {
            return -1;
        }
        connected
            .iter()
            .filter_map(|input| {
                input
                    .output_handle()
                    .map(|output| output.get_num_samples_overhead())
            })
            .min()
            .unwrap_or(-1)
    }

    /// Push audio to all connected outputs.
    pub fn push_audio(&self, in_buffer: Option<&[f32]>, in_num_samples: i32) -> i32 {
        let mut connected = self
            .connected_outputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.add_pending_patches(&mut connected);
        if connected.is_empty() {
            return -1;
        }
        let mut minimum_pushed = i32::MAX;
        for index in (0..connected.len()).rev() {
            let pushed = connected[index].push_audio(in_buffer, in_num_samples);
            if pushed == -1 {
                connected.swap_remove(index);
            } else {
                minimum_pushed = minimum_pushed.min(pushed);
            }
        }
        minimum_pushed
    }

    /// Move pending outputs into connected inputs.
    fn add_pending_patches(&self, connected: &mut Vec<FPatchInput>) {
        let mut pending = self
            .pending_outputs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        for output in pending.drain(..) {
            connected.push(FPatchInput::new(Some(output)));
        }
    }
}

/// Combined patch mixer and splitter.
#[derive(Default)]
pub struct FPatchMixerSplitter {
    mixer: FPatchMixer,
    splitter: FPatchSplitter,
    intermediate_buffer: Vec<f32>,
}

impl FPatchMixerSplitter {
    /// Create an empty mixer/splitter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a new mixer input.
    pub fn add_new_input(&self, max_latency_in_samples: i32, in_gain: f32) -> FPatchInput {
        self.mixer.add_new_input(max_latency_in_samples, in_gain)
    }

    /// Add an existing mixer input.
    pub fn add_new_input_handle(&self, in_input: &FPatchInput) {
        self.mixer.add_new_input_handle(in_input);
    }

    /// Remove a mixer input.
    pub fn remove_patch(&self, in_input: &FPatchInput) {
        self.mixer.remove_patch(in_input);
    }

    /// Add a new splitter output.
    pub fn add_new_output(
        &self,
        max_latency_in_samples: i32,
        in_gain: f32,
    ) -> FPatchOutputStrongPtr {
        self.splitter.add_new_patch(max_latency_in_samples, in_gain)
    }

    /// Add an existing splitter output.
    pub fn add_new_output_handle(&self, in_output: &FPatchOutputStrongPtr) {
        self.splitter.add_new_patch_handle(in_output);
    }

    /// Mix inputs and forward to outputs.
    pub fn process_audio(&mut self) {
        let num_samples_to_pop = self.mixer.max_number_of_samples_that_can_be_popped();
        let num_samples_to_push = self.splitter.max_number_of_samples_that_can_be_pushed();
        let num_samples_to_forward = num_samples_to_pop.min(num_samples_to_push);
        if num_samples_to_forward <= 0 {
            return;
        }
        let count = num_samples_to_forward as usize;
        self.intermediate_buffer = vec![0.0f32; count];
        self.mixer
            .pop_audio(&mut self.intermediate_buffer, num_samples_to_forward, false);
        self.splitter
            .push_audio(Some(&self.intermediate_buffer), num_samples_to_forward);
    }
}
