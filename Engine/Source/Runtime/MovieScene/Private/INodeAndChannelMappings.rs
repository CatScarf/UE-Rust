/// Editor node-to-channel mapping descriptor matching UE 6 INodeAndChannelMappings.
pub trait INodeAndChannelMappings {
    /// Return human-readable display name for a mapped channel index.
    fn get_channel_display_name(&self, channel_index: usize) -> Option<&str>;
}
