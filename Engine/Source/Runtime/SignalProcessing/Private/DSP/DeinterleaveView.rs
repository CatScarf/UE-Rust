/// One contiguous channel extracted from an interleaved audio view.
pub struct TChannel<T> {
    pub values: Vec<T>,
    pub channel_index: usize,
}

/// View that exposes contiguous channels from an interleaved sample slice.
pub struct TDeinterleaveView<'a, T> {
    interleaved_array: &'a [T],
    num_channels: usize,
    num_elements_per_channel: usize,
}

impl<'a, T> TDeinterleaveView<'a, T> {
    /// Create a view over interleaved data with the requested channel count.
    pub fn new(in_interleaved_array: &'a [T], in_num_channels: usize) -> Self {
        assert!(in_num_channels > 0, "Channel count must be positive");
        assert!(
            in_interleaved_array.len().is_multiple_of(in_num_channels),
            "Interleaved array length must be divisible by channel count"
        );
        Self {
            interleaved_array: in_interleaved_array,
            num_channels: in_num_channels,
            num_elements_per_channel: in_interleaved_array.len() / in_num_channels,
        }
    }

    /// Return the number of channels in the view.
    pub fn get_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Return the number of elements in each channel.
    pub fn get_num_elements_per_channel(&self) -> usize {
        self.num_elements_per_channel
    }

    /// Return an iterator over channels in ascending channel-index order.
    pub fn begin(&self) -> TChannelIterator<'a, T> {
        TChannelIterator {
            view: TDeinterleaveView {
                interleaved_array: self.interleaved_array,
                num_channels: self.num_channels,
                num_elements_per_channel: self.num_elements_per_channel,
            },
            channel_index: Some(0),
        }
    }

    /// Return the end iterator marker.
    pub fn end(&self) -> TChannelIterator<'a, T> {
        TChannelIterator {
            view: TDeinterleaveView {
                interleaved_array: self.interleaved_array,
                num_channels: self.num_channels,
                num_elements_per_channel: self.num_elements_per_channel,
            },
            channel_index: None,
        }
    }

    /// Fill an output vector with one contiguous channel.
    pub fn fill_channel(&self, channel_index: usize, out_values: &mut Vec<T>)
    where
        T: Clone,
    {
        out_values.clear();
        if channel_index >= self.num_channels {
            return;
        }
        out_values.reserve(self.num_elements_per_channel);
        for out_pos in 0..self.num_elements_per_channel {
            let interleaved_pos = out_pos * self.num_channels + channel_index;
            if let Some(value) = self.interleaved_array.get(interleaved_pos) {
                out_values.push(value.clone());
            }
        }
    }
}

/// Iterator over contiguous channels exposed by a deinterleave view.
pub struct TChannelIterator<'a, T> {
    view: TDeinterleaveView<'a, T>,
    channel_index: Option<usize>,
}

impl<'a, T> TChannelIterator<'a, T> {
    /// Return the current channel index or nothing at the end iterator.
    pub fn get_channel_index(&self) -> Option<usize> {
        self.channel_index
    }
}

impl<'a, T: Clone> Iterator for TChannelIterator<'a, T> {
    type Item = TChannel<T>;

    /// Extract the next channel and advance the iterator.
    fn next(&mut self) -> Option<Self::Item> {
        let channel_index = self.channel_index?;
        let mut values = Vec::new();
        self.view.fill_channel(channel_index, &mut values);
        if channel_index + 1 < self.view.num_channels {
            self.channel_index = Some(channel_index + 1);
        } else {
            self.channel_index = None;
        }
        Some(TChannel {
            values,
            channel_index,
        })
    }
}

/// Range-iterable wrapper around a deinterleave view.
pub struct TAutoDeinterleaveView<'a, T> {
    view: TDeinterleaveView<'a, T>,
}

impl<'a, T> TAutoDeinterleaveView<'a, T> {
    /// Create an auto-deinterleave view over interleaved data.
    pub fn new(in_interleaved_array: &'a [T], in_num_channels: usize) -> Self {
        Self {
            view: TDeinterleaveView::new(in_interleaved_array, in_num_channels),
        }
    }
}

impl<'a, T: Clone> IntoIterator for TAutoDeinterleaveView<'a, T> {
    type Item = TChannel<T>;
    type IntoIter = TChannelIterator<'a, T>;

    /// Return an iterator over all channels in the view.
    fn into_iter(self) -> Self::IntoIter {
        self.view.begin()
    }
}
