/// One unit of work scheduled in the mixer rendering pass.
pub trait IAudioMixerRenderStep: Send {
    /// Perform the render step's work.
    fn do_render_step(&mut self);
    /// Return the debug display name of the render step.
    fn get_render_step_name(&self) -> &str;
}
