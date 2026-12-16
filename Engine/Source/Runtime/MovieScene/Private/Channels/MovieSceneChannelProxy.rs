use crate::movie_scene_channel_editor_data::FMovieSceneChannelMetaData;
use crate::movie_scene_channel_handle::FMovieSceneChannelHandle;

/// Grouped entry of same-typed channels inside a proxy matching UE 6 FMovieSceneChannelEntry.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneChannelEntry {
    pub channel_type_name: String,
    pub channel_ids: Vec<u64>,
    pub metadata: Vec<FMovieSceneChannelMetaData>,
}

/// Section channel registry matching UE 6 FMovieSceneChannelProxy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneChannelProxy {
    pub proxy_id: u64,
    pub entries: Vec<FMovieSceneChannelEntry>,
}

impl FMovieSceneChannelProxy {
    /// Return total number of channels across all typed entries matching UE 6 NumChannels.
    pub fn num_channels(&self) -> usize {
        self.entries.iter().map(|e| e.channel_ids.len()).sum()
    }

    /// Insert or update a typed entry sorted lexically by `channel_type_name`.
    pub fn add_entry(&mut self, entry: FMovieSceneChannelEntry) {
        let pos = self
            .entries
            .partition_point(|e| e.channel_type_name.as_str() < entry.channel_type_name.as_str());
        if self
            .entries
            .get(pos)
            .is_some_and(|e| e.channel_type_name == entry.channel_type_name)
        {
            self.entries[pos] = entry;
        } else {
            self.entries.insert(pos, entry);
        }
    }

    /// Binary search an entry by `channel_type_name` matching UE 6 FindEntry.
    pub fn find_entry(&self, channel_type_name: &str) -> Option<&FMovieSceneChannelEntry> {
        self.entries
            .binary_search_by(|e| e.channel_type_name.as_str().cmp(channel_type_name))
            .ok()
            .and_then(|idx| self.entries.get(idx))
    }

    /// Create a typed handle referencing channel `index` in `channel_type_name`.
    pub fn make_handle(&self, channel_type_name: &str, index: usize) -> FMovieSceneChannelHandle {
        FMovieSceneChannelHandle::new(self.proxy_id, channel_type_name, index)
    }
}
