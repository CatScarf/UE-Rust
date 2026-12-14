use super::{Action, EditorWindow, Event, FWindowsApplication, FWindowsWindow, Options, Point};
use level_editor::EPlaySessionState as State;
use ue_launch::{FLocalPlayer, FPlayerAssets};

struct FPlaySession<'a> {
    player: FLocalPlayer<'a>,
    drag: Option<Point>,
    pan: bool,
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
        let flying =
            editor.editor.simulating && editor.editor.fly(editor.canvas.draw.bounds, dt as f32);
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
            let first = editor.editor.play_camera.is_none();
            editor.editor.play_camera = Some(pose);
            if first && editor.editor.simulating {
                editor.editor.enter_simulation()
            }
            if state == State::Step {
                editor.editor.play_state = State::Paused
            }
        }
        let keep = editor
            .render(window, options)
            .map_err(|e| format!("PIE render: {e}"))?;
        if keep
            && (state == State::Playing || flying)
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
            | Action::PossessEjectPlayer
            | Action::SingleFrameAdvance),
        ) = editor.hit_test(point)
        {
            self.last = None;
            if matches!(
                command,
                Action::PausePlaySession | Action::PossessEjectPlayer
            ) {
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
                && !editor.editor.simulating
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
            Event::Key(119) => {
                self.release(window)
                    .map_err(|e| format!("Release before viewport swap: {e}"))?;
                self.player.blur();
                editor.editor.execute(Action::PossessEjectPlayer);
                self.last = None;
            }
            Event::Key(key) | Event::KeyUp(key) if editor.editor.simulating => {
                if self.drag.is_some() {
                    editor
                        .editor
                        .flight_key(key, matches!(event, Event::Key(_)));
                }
            }
            Event::ControlKey(_) if editor.editor.simulating => {}
            Event::RightButton(down, x, y) | Event::MiddleButton(down, x, y)
                if editor.editor.simulating =>
            {
                if down {
                    let b = editor.canvas.draw.bounds;
                    let p = editor.canvas.transform.local(Point { x, y });
                    if editor.editor.view(b.width(), b.height()).rect.contains(p) {
                        window
                            .capture()
                            .map_err(|e| format!("Capture simulation viewport: {e}"))?;
                        self.drag = Some(Point { x, y });
                        self.pan = matches!(event, Event::MiddleButton(..));
                        self.last = None;
                    }
                } else {
                    editor.editor.stop_flight();
                    self.release(window)
                        .map_err(|e| format!("End simulation navigation: {e}"))?;
                }
            }
            Event::Wheel(steps, x, y) if editor.editor.simulating => {
                let b = editor.canvas.draw.bounds;
                let p = editor.canvas.transform.local(Point { x, y });
                let view = editor.editor.view(b.width(), b.height());
                if self.drag.is_some() {
                    editor.editor.flight_speed(steps)
                } else if view.rect.contains(p) {
                    editor.editor.zoom(&view, Some(p), steps)
                }
            }
            Event::Button(true, x, y, _) | Event::DoubleClick(x, y, _)
                if matches!(
                    editor.hit_test(Point { x, y }),
                    Some(Action::Exit | Action::Maximize | Action::Minimize | Action::DragWindow)
                ) =>
            {
                return editor
                    .event(window, options, event)
                    .map_err(|e| format!("Play window: {e}"));
            }
            Event::Key(key) | Event::ControlKey(key) => self.player.keyboard(key, true),
            Event::KeyUp(key) => self.player.keyboard(key, false),
            Event::Button(true, x, y, _) | Event::DoubleClick(x, y, _) => self
                .click(editor, window, Point { x, y })
                .map_err(|e| format!("PIE click: {e}"))?,
            Event::Button(false, ..) | Event::Blur => {
                self.release(window)
                    .map_err(|e| format!("End game interaction: {e}"))?;
                editor.editor.stop_flight();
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
                    if editor.editor.simulating {
                        let previous = editor.canvas.transform.local(last);
                        editor.editor.navigate(
                            editor.canvas.draw.bounds,
                            editor.pointer.x - previous.x,
                            editor.pointer.y - previous.y,
                            self.pan,
                        );
                    } else {
                        self.player.mouse(x - last.x, y - last.y);
                    }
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
        let bounds = self.canvas.draw.bounds;
        let start = self.editor.play_start(bounds.width(), bounds.height());
        let mut assets = FPlayerAssets::from_project_at(project, &self.editor.world, start)
            .map_err(|e| format!("Play {}: {e}", project.display()))?;
        let player = assets.bind().map_err(|e| format!("Play input: {e}"))?;
        let mut session = FPlaySession {
            player,
            drag: None,
            pan: false,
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
