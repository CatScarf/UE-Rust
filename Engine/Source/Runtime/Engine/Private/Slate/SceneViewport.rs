use application_core::FWindowsWindow;

pub struct FCameraInput {
    pub delta: [i32; 2],
    pub wheel: f32,
    pub ended: bool,
}

/// Own the native pointer only while the game viewport has input focus.
pub struct FSceneViewport<'w> {
    window: &'w FWindowsWindow,
    anchor: Option<(i32, i32)>,
    high_precision: bool,
    absolute: std::cell::Cell<Option<[i32; 2]>>,
}

impl<'w> FSceneViewport<'w> {
    /// Attach a game viewport without changing foreground focus.
    pub fn new(window: &'w FWindowsWindow) -> Self {
        Self {
            window,
            anchor: None,
            high_precision: false,
            absolute: Default::default(),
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
        if !self.window.is_remote_session() {
            match self.window.set_high_precision_mouse_mode(true) {
                Ok(()) => self.high_precision = true,
                Err(error) => tracing::warn!(%error,"Using desktop pointer deltas"),
            }
        }
        self.window.show_cursor(false);
        self.anchor = Some((x, y));
        Ok(())
    }

    /// Convert absolute tablet reports to deltas without jumping on first contact.
    pub fn raw_delta(&self, mouse: application_core::FRawMouseInput) -> [i32; 2] {
        if !mouse.absolute {
            self.absolute.set(None);
            return mouse.movement;
        }
        let Some(previous) = self.absolute.replace(Some(mouse.movement)) else {
            return [0; 2];
        };
        std::array::from_fn(|i| mouse.movement[i] - previous[i])
    }

    /// Report camera motion and the release of the button that began navigation.
    pub fn navigation_input(
        &self,
        event: &application_core::Event,
        pan: bool,
    ) -> Result<Option<FCameraInput>, String> {
        use application_core::Event;
        let input = match *event {
            Event::RawMouse(mouse) => {
                let mut ended = false;
                mouse.buttons(|key, down| ended |= !down && key == if pan { 4 } else { 2 });
                (self.raw_delta(mouse), mouse.wheel, ended)
            }
            Event::Pointer(..) => {
                let (dx, dy) = self
                    .pointer_delta()
                    .map_err(|e| format!("Read camera pointer: {e}"))?
                    .unwrap_or_default();
                ([dx, dy], 0., false)
            }
            Event::MiddleButton(down, ..) => ([0; 2], 0., pan && !down),
            Event::RightButton(down, ..) => ([0; 2], 0., !pan && !down),
            Event::Wheel(steps, ..) => ([0; 2], steps, false),
            Event::Button(..) | Event::DoubleClick(..) => ([0; 2], 0., false),
            _ => return Ok(None),
        };
        Ok(Some(FCameraInput {
            delta: input.0,
            wheel: input.1,
            ended: input.2,
        }))
    }

    /// Consume mouse travel only while the native window owns focus and capture.
    pub fn pointer_delta(&self) -> Result<Option<(i32, i32)>, String> {
        let Some((x, y)) = self.anchor else {
            return Ok(None);
        };
        if self.high_precision || self.lost_focus() {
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
            self.absolute.set(None);
            let unregister = if std::mem::take(&mut self.high_precision) {
                self.window.set_high_precision_mouse_mode(false)
            } else {
                Ok(())
            };
            self.window.show_cursor(true);
            self.window
                .release_capture()
                .map_err(|e| format!("Release game viewport: {e}"))?;
            unregister.map_err(|e| format!("Restore desktop mouse: {e}"))?;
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
