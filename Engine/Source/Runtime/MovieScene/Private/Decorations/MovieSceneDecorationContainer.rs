/// Dynamic decoration list attached to tracks or sections matching UE 6 FMovieSceneDecorationContainer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneDecorationContainer {
    pub decorations: Vec<String>,
}

impl FMovieSceneDecorationContainer {
    /// Add a decoration type tag if not already present.
    pub fn add_decoration(&mut self, decoration_name: impl Into<String>) {
        let name = decoration_name.into();
        if !self.decorations.contains(&name) {
            self.decorations.push(name);
        }
    }

    /// Remove a decoration type tag by name.
    pub fn remove_decoration(&mut self, decoration_name: &str) -> bool {
        let before = self.decorations.len();
        self.decorations.retain(|d| d != decoration_name);
        self.decorations.len() != before
    }
}
