use application_core::FWindowsWindow;

/// Own the native pointer only while the game viewport has input focus.
pub struct FSceneViewport<'w> {
    window: &'w FWindowsWindow,
    anchor: Option<(i32, i32)>,
}

impl<'w> FSceneViewport<'w> {
    /// Attach a game viewport without changing foreground focus.
    pub fn new(window: &'w FWindowsWindow) -> Self {
        Self {
            window,
            anchor: None,
        }
    }

    /// Report capture owned by this viewport rather than a surrounding Slate drag.
    pub fn captured(&self) -> bool {
        self.anchor.is_some()
    }

    /// Detect focus changes even before a queued blur reaches the game thread.
    pub fn lost_focus(&self) -> bool {
        self.captured() && (!self.window.has_capture() || !self.window.focused())
    }

    /// Begin relative mouse input at the physical center of the active viewport.
    pub fn acquire_focus_and_capture(&mut self, x: i32, y: i32) -> Result<(), String> {
        if self.captured() || !self.window.focused() {
            return Ok(());
        }
        self.window
            .capture()
            .map_err(|e| format!("Capture viewport: {e}"))?;
        if let Err(e) = self.window.relative_pointer(x, y) {
            self.window
                .release_capture()
                .map_err(|release| format!("Center viewport: {e}, release: {release}"))?;
            return Err(format!("Center viewport: {e}"));
        }
        self.window.show_cursor(false);
        self.anchor = Some((x, y));
        Ok(())
    }

    /// Consume mouse travel only while the native window owns focus and capture.
    pub fn pointer_delta(&self) -> Result<Option<(i32, i32)>, String> {
        let Some((x, y)) = self.anchor else {
            return Ok(None);
        };
        if self.lost_focus() {
            return Ok(None);
        }
        self.window
            .relative_pointer(x, y)
            .map(Some)
            .map_err(|e| format!("Read relative input: {e}"))
    }

    /// Return the cursor to the editor or desktop exactly once.
    pub fn on_focus_lost(&mut self) -> Result<(), String> {
        if self.anchor.take().is_some() {
            self.window.show_cursor(true);
            self.window
                .release_capture()
                .map_err(|e| format!("Release game viewport: {e}"))?;
        }
        Ok(())
    }
}

impl Drop for FSceneViewport<'_> {
    /// Restore the thread's cursor count on early return and unwind.
    fn drop(&mut self) {
        if let Err(error) = self.on_focus_lost() {
            tracing::error!(%error,"Viewport cleanup failed");
        }
    }
}
