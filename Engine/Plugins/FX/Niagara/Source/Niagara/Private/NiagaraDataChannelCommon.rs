/// Published slice metadata dispatched on new NDC elements (`FNiagaraDataChannelUpdateContext`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelUpdateContext {
    pub reader_id: Option<u64>,
    pub first_new_data_index: i32,
    pub last_new_data_index: i32,
    pub new_element_count: i32,
}

impl FNiagaraDataChannelUpdateContext {
    /// Construct an update context covering `[first_index, first_index + count - 1]`.
    pub fn from_range(reader_id: Option<u64>, first_index: i32, count: i32) -> Self {
        let clamped_count = count.max(0);
        let last_index = if clamped_count > 0 {
            first_index + clamped_count - 1
        } else {
            first_index
        };
        Self {
            reader_id,
            first_new_data_index: first_index,
            last_new_data_index: last_index,
            new_element_count: clamped_count,
        }
    }
}
