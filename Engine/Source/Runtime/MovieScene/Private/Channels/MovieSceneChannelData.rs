use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FKeyHandle};

/// Keyframe time/value array helper with stable FKeyHandle lookup matching UE 6 TMovieSceneChannelData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneChannelData<T> {
    pub times: Vec<FFrameNumber>,
    pub values: Vec<T>,
    pub handles: Vec<FKeyHandle>,
    pub next_handle: u32,
}

impl<T: Clone> FMovieSceneChannelData<T> {
    /// Insert a key at `time` keeping `times` sorted ascending and returning its FKeyHandle.
    pub fn add_key(&mut self, time: FFrameNumber, value: T) -> FKeyHandle {
        let idx = self.times.partition_point(|t| *t <= time);
        let handle = FKeyHandle(self.next_handle.max(1));
        self.next_handle = handle.0.saturating_add(1);
        self.times.insert(idx, time);
        self.values.insert(idx, value);
        self.handles.insert(idx, handle);
        handle
    }

    /// Update an existing key at exact `time` or insert a new key if none matches.
    pub fn update_or_add_key(&mut self, time: FFrameNumber, value: T) -> FKeyHandle {
        if let Ok(idx) = self.times.binary_search(&time) {
            self.values[idx] = value;
            return self.handles[idx];
        }
        self.add_key(time, value)
    }

    /// Remove the key referenced by `handle` and return true when found.
    pub fn delete_key(&mut self, handle: FKeyHandle) -> bool {
        if let Some(idx) = self.handles.iter().position(|&h| h == handle) {
            self.times.remove(idx);
            self.values.remove(idx);
            self.handles.remove(idx);
            return true;
        }
        false
    }

    /// Find the array index of `handle`.
    pub fn get_index(&self, handle: FKeyHandle) -> Option<usize> {
        self.handles.iter().position(|&h| h == handle)
    }

    /// Offset all stored key times by `delta`.
    pub fn offset(&mut self, delta: FFrameNumber) {
        for t in &mut self.times {
            t.0 = t.0.saturating_add(delta.0);
        }
    }

    /// Dilate all key times about `origin` by `dilation_factor`.
    pub fn dilate(&mut self, origin: FFrameNumber, dilation_factor: f64) {
        for t in &mut self.times {
            let scaled = origin.0 as f64 + ((t.0 - origin.0) as f64) * dilation_factor;
            t.0 = scaled.round() as i32;
        }
    }

    /// Rescale key times from `source_rate` to `dest_rate`.
    pub fn change_frame_resolution(&mut self, source_rate: FFrameRate, dest_rate: FFrameRate) {
        if source_rate.numerator == 0 || dest_rate.denominator == 0 {
            return;
        }
        let scale = (source_rate.denominator as f64 * dest_rate.numerator as f64)
            / (source_rate.numerator as f64 * dest_rate.denominator as f64);
        for t in &mut self.times {
            t.0 = ((t.0 as f64) * scale).round() as i32;
        }
    }
}
