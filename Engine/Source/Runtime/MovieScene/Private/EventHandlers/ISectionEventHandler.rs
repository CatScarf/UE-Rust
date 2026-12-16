/// Section mutation notification interface matching UE 6 UE::MovieScene::ISectionEventHandler.
pub trait ISectionEventHandler {
    /// Invoked when a section range or payload is modified.
    fn on_section_modified(&mut self, section_index: usize);
}
