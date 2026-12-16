/// Source metadata identifying who requested pre-animated state capture matching UE 6 FPreAnimatedStateMetaData.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FPreAnimatedStateMetaData {
    pub root_instance_handle: u32,
    pub entry_index: u32,
    pub wants_restore_state: bool,
}
