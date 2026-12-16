/// Folder mutation notification interface matching UE 6 UE::MovieScene::IFolderEventHandler.
pub trait IFolderEventHandler {
    /// Invoked when a child folder or track is added to `folder_name`.
    fn on_folder_modified(&mut self, folder_name: &str);
}
