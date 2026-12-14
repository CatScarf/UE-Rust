use super::{Action, EditorWindow, Event, FWindowsApplication, FWindowsWindow, Options, Point};
use level_editor::EPlaySessionState as State;
use ue_launch::{FLocalPlayer, FPlayerAssets};

struct FPlaySession<'a> {
    player: FLocalPlayer<'a>,
    drag: Option<Point>,
    frame_delta: f64,
    last: Option<std::time::Instant>,
}

impl FPlaySession<'_> {
    /// Release any pointer grab before returning input to Slate.
    fn release(&mut self, window: &FWindowsWindow) -> Result<(), String> {
        if self.drag.take().is_some() && window.has_capture() {
            window
                .release_capture()
                .map_err(|e| format!("Release game pointer: {e}"))?;
        }
        Ok(())
    }

    /// Advance only the game camera and pawn while preserving the editor's viewport state.
    fn paint(
        &mut self,
        editor: &mut EditorWindow,
        window: &FWindowsWindow,
        options: &mut Options,
    ) -> Result<bool, String> {
        let now = std::time::Instant::now();
        let dt = self
            .last
            .replace(now)
            .map_or(0., |t| now.duration_since(t).as_secs_f64());
        let state = editor.editor.play_state;
        if state != State::Paused {
            if state == State::Playing && dt > 0. {
                self.frame_delta = dt
            }
            let advance = if state == State::Step {
                self.frame_delta
            } else {
                dt
            };
            let pose = self
                .player
                .tick_delta(&editor.editor.world, advance)
                .map_err(|e| format!("PIE advance: {e}"))?;
            editor.editor.play_camera = Some(pose);
            if state == State::Step {
                editor.editor.play_state = State::Paused
            }
        }
        let keep = editor
            .render(window, options)
            .map_err(|e| format!("PIE render: {e}"))?;
        if keep
            && state == State::Playing
            && window.focused()
            && window.size().map_err(|e| format!("PIE size: {e}"))?.0 > 0
        {
            window
                .invalidate()
                .map_err(|e| format!("PIE refresh: {e}"))?;
        }
        Ok(keep)
    }

    /// Resolve play controls against Slate's current physical hit grid.
    fn click(
        &mut self,
        editor: &mut EditorWindow,
        window: &FWindowsWindow,
        point: Point,
    ) -> Result<(), String> {
        let local = editor.canvas.transform.local(point);
        editor.pointer = local;
        if let Some(
            command @ (Action::PausePlaySession
            | Action::ResumePlaySession
            | Action::StopPlaySession
            | Action::SingleFrameAdvance),
        ) = editor.hit_test(point)
        {
            self.last = None;
            if command == Action::PausePlaySession {
                self.player.blur()
            }
            editor.editor.execute(command);
        } else {
            let bounds = editor.canvas.draw.bounds;
            if editor
                .editor
                .view(bounds.width(), bounds.height())
                .rect
                .contains(local)
                && editor.editor.play_state == State::Playing
            {
                window
                    .capture()
                    .map_err(|e| format!("Capture game pointer: {e}"))?;
                self.drag = Some(point);
            }
        }
        Ok(())
    }

    /// Keep gameplay input separate from editor shortcuts and transform tools.
    fn event(
        &mut self,
        editor: &mut EditorWindow,
        window: &FWindowsWindow,
        options: &mut Options,
        event: Event,
    ) -> Result<bool, String> {
        match event {
            Event::Paint => {
                return self
                    .paint(editor, window, options)
                    .map_err(|e| format!("Game viewport: {e}"));
            }
            Event::Key(27) => editor.editor.execute(Action::StopPlaySession),
            Event::Key(key) | Event::ControlKey(key) => self.player.keyboard(key, true),
            Event::KeyUp(key) => self.player.keyboard(key, false),
            Event::Button(true, x, y, _) | Event::DoubleClick(x, y, _) => self
                .click(editor, window, Point { x, y })
                .map_err(|e| format!("PIE click: {e}"))?,
            Event::Button(false, ..) | Event::Blur => {
                self.release(window)
                    .map_err(|e| format!("End game interaction: {e}"))?;
                if matches!(event, Event::Blur) {
                    self.last = None;
                    self.player.blur()
                }
            }
            Event::Pointer(x, y) => {
                editor.pointer = editor.canvas.transform.local(Point { x, y });
                if let Some(last) = self.drag.take()
                    && window.has_capture()
                {
                    self.player.mouse(x - last.x, y - last.y);
                    self.drag = Some(Point { x, y });
                }
            }
            _ => {}
        }
        Ok(editor.editor.play_state.active())
    }
}

impl EditorWindow {
    /// Own generated script storage for exactly the lifetime of the selected viewport session.
    pub(super) fn play_level(
        &mut self,
        app: &FWindowsApplication,
        options: &mut Options,
        mut drain: impl FnMut(&mut Self),
    ) -> Result<bool, String> {
        let project = self
            .editor
            .project_file
            .as_deref()
            .ok_or("No active game project")?;
        let mut assets = FPlayerAssets::from_project(project, &self.editor.world)
            .map_err(|e| format!("Play {}: {e}", project.display()))?;
        let player = assets.bind().map_err(|e| format!("Play input: {e}"))?;
        let mut session = FPlaySession {
            player,
            drag: None,
            frame_delta: 0.,
            last: None,
        };
        self.end_navigation();
        self.editor.play_state = State::Playing;
        self.editor.tooltip = None;
        app.window
            .invalidate()
            .map_err(|e| format!("Start PIE: {e}"))?;
        let result = app.run(|event| {
            drain(self);
            session.event(self, &app.window, options, event)
        });
        session
            .release(&app.window)
            .map_err(|e| format!("Stop PIE: {e}"))?;
        result.map_err(|e| format!("Play session: {e}"))?;
        Ok(self.editor.play_state == State::Idle)
    }
}
