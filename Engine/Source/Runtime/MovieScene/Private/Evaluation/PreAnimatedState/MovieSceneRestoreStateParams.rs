/// Context parameters passed when restoring pre-animated state matching UE 6 FRestoreStateParams.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRestoreStateParams {
    pub terminal_instance_handle: u32,
    pub restore_global_state: bool,
}
