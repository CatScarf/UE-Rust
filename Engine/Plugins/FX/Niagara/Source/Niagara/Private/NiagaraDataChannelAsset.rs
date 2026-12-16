use std::collections::BTreeMap;

/// Channel configuration properties preserved when swapping `DataChannel` class in `UNiagaraDataChannelAsset`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelAssetPayload {
    pub channel_class: String,
    pub properties: BTreeMap<String, String>,
}

/// Asset wrapper preserving properties across DataChannel class swaps (`UNiagaraDataChannelAsset`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataChannelAsset {
    pub data_channel: Option<FNiagaraDataChannelAssetPayload>,
    pub cached_pre_change_data_channel: Option<FNiagaraDataChannelAssetPayload>,
}

impl UNiagaraDataChannelAsset {
    /// Cache existing DataChannel before editor swap matching `PreEditChange`.
    pub fn pre_edit_change(&mut self, property_name: &str) {
        if property_name == "DataChannel"
            && let Some(current) = &self.data_channel
        {
            self.cached_pre_change_data_channel = Some(current.clone());
        }
    }

    /// Copy compatible properties from cached pre-change channel onto new channel (`PostEditChangeProperty`).
    pub fn post_edit_change_property(&mut self, property_name: &str) {
        if property_name == "DataChannel"
            && let Some(prev) = self.cached_pre_change_data_channel.take()
            && let Some(curr) = self.data_channel.as_mut()
        {
            for (k, v) in prev.properties {
                curr.properties.entry(k).or_insert(v);
            }
        }
    }
}
