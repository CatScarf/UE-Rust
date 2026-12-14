use super::{Action, EditorWindow, Event, FWindowsApplication, FWindowsWindow, Options, Point};
use level_editor::EPlaySessionState as State;
use ue_launch::{FLocalPlayer, FPlayerAssets};

struct FPlaySession<'a, 'w> {
    player: FLocalPlayer<'a>,
    viewport: ue_engine::FSceneViewport<'w>,
    frame_delta: f64,
    last: Option<std::time::Instant>,
}

impl FPlaySession<'_, '_> {
    /// Give the game an unbounded relative pointer until focus changes or Shift+F1.
    fn focus_game(&mut self, editor: &EditorWindow, window: &FWindowsWindow) -> Result<(), String> {
        if self.player.show_cursor() || self.viewport.captured() || !window.focused() {
            return Ok(());
        }
        let bounds = editor.canvas.draw.bounds;
        let rect = editor.editor.view(bounds.width(), bounds.height()).rect;
        let scale = editor.canvas.transform.scale();
        let center = Point {
            x: ((rect.min.x + rect.max.x) as f32 * 0.5 * scale).round() as i32,
            y: ((rect.min.y + rect.max.y) as f32 * 0.5 * scale).round() as i32,
        };
        self.viewport
            .acquire_focus_and_capture(center.x, center.y)
            .map_err(|e| format!("Focus PIE: {e}"))
    }

    /// Release any pointer grab before returning input to Slate.
    fn release(&mut self) -> Result<(), String> {
        if self.viewport.captured() {
            self.viewport
                .on_focus_lost()
                .map_err(|e| format!("Release PIE: {e}"))?;
            self.player.blur();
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
        editor.editor.tick_audio();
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
            self.player
                .publish(&mut editor.editor.world)
                .map_err(|e| format!("PIE scene: {e}"))?;
            let first = editor.editor.play_camera.is_none();
            editor.editor.play_camera = Some(pose);
            if self.player.show_cursor() {
                let b = editor.canvas.draw.bounds;
                let mut view = editor.editor.view(b.width(), b.height());
                self.player.configure_view(&mut view, pose);
                self.player.set_view(&view);
                window
                    .set_hand_cursor(!editor.editor.simulating && self.player.hand_cursor())
                    .map_err(|e| format!("PIE cursor: {e}"))?;
            }
            if first && editor.editor.simulating {
                editor.editor.enter_simulation()
            }
            if state == State::Step {
                editor.editor.play_state = State::Paused
            }
        }
        let keep = editor
            .render(window, options, Some(&mut self.player))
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
                self.focus_game(editor, window)
                    .map_err(|e| format!("Enter game viewport: {e}"))?;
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
        if editor
            .camera_input(&event)
            .map_err(|e| format!("Simulation camera: {e}"))?
        {
            return Ok(true);
        }
        if self.viewport.lost_focus() {
            self.release()
                .map_err(|e| format!("Lost game capture: {e}"))?;
        }
        if self.player.show_cursor() && matches!(event, Event::PointerLeave | Event::Blur) {
            self.player.blur()
        }
        if self.player.show_cursor() && !editor.editor.simulating {
            let (x, y, button) = match event {
                Event::Button(down, x, y, _) => (x, y, Some(down)),
                Event::DoubleClick(x, y, _) => (x, y, Some(true)),
                Event::Pointer(x, y) => (x, y, None),
                _ => (0, 0, None),
            };
            if button.is_some() || matches!(event, Event::Pointer(..)) {
                let point = editor.canvas.transform.local(Point { x, y });
                editor.pointer = point;
                self.player.pointer(point);
                let b = editor.canvas.draw.bounds;
                let inside = editor
                    .editor
                    .view(b.width(), b.height())
                    .rect
                    .contains(point);
                if let Some(down) = button
                    && (!down || inside)
                    && editor.editor.play_state == State::Playing
                {
                    self.player.keyboard(1, down);
                    if inside {
                        return Ok(true);
                    }
                }
            }
        } else if !self.player.show_cursor()
            && self
                .player
                .viewport_input(&self.viewport, &event)
                .map_err(|e| format!("PIE input: {e}"))?
        {
            return Ok(true);
        }
        match event {
            Event::ShiftKey(0x70) => {
                self.release()
                    .map_err(|e| format!("Return pointer to Slate: {e}"))?;
                editor.editor.stop_flight();
            }
            Event::Paint => {
                return self
                    .paint(editor, window, options)
                    .map_err(|e| format!("Game viewport: {e}"));
            }
            Event::Key(27) => editor.editor.execute(Action::StopPlaySession),
            Event::Key(119) => {
                self.release()
                    .map_err(|e| format!("Release before viewport swap: {e}"))?;
                self.player.blur();
                editor.editor.execute(Action::PossessEjectPlayer);
                self.last = None;
            }
            Event::Key(key) | Event::KeyUp(key) if editor.editor.simulating => {
                if editor.navigation.is_some() {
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
                        let mode = if matches!(event, Event::MiddleButton(..)) {
                            super::Navigation::Pan
                        } else {
                            super::Navigation::Look
                        };
                        editor.pointer = p;
                        editor
                            .begin_navigation(mode, x, y)
                            .map_err(|e| format!("Simulation navigation: {e}"))?;
                        self.last = None;
                    }
                }
            }
            Event::Wheel(steps, x, y, _) if editor.editor.simulating => {
                let b = editor.canvas.draw.bounds;
                let p = editor.canvas.transform.local(Point { x, y });
                let view = editor.editor.view(b.width(), b.height());
                if editor.navigation.is_some() {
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
            Event::Key(key) | Event::ControlKey(key) if self.viewport.captured() => {
                self.player.keyboard(key, true)
            }
            Event::KeyUp(key) if self.viewport.captured() => self.player.keyboard(key, false),
            Event::Button(true, x, y, _) | Event::DoubleClick(x, y, _) => self
                .click(editor, window, Point { x, y })
                .map_err(|e| format!("PIE click: {e}"))?,
            Event::Button(false, ..) | Event::Blur => {
                self.release()
                    .map_err(|e| format!("End game interaction: {e}"))?;
                editor.editor.stop_flight();
                if matches!(event, Event::Blur) {
                    self.last = None;
                    self.player.blur()
                }
            }
            Event::Pointer(x, y) => {
                editor.pointer = editor.canvas.transform.local(Point { x, y });
            }
            _ => {}
        }
        Ok(editor.editor.play_state.active())
    }
}

impl EditorWindow<'_> {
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
        let mut player = assets.bind().map_err(|e| format!("Play input: {e}"))?;
        player
            .prepare_character()
            .map_err(|e| format!("Load PIE mesh: {e}"))?;
        let mut session = FPlaySession {
            player,
            viewport: ue_engine::FSceneViewport::new(&app.window),
            frame_delta: 0.,
            last: None,
        };
        self.end_navigation()
            .map_err(|e| format!("Enter PIE: {e}"))?;
        self.editor.begin_play_session();
        self.editor.show_tooltips = false;
        app.window
            .invalidate()
            .map_err(|e| format!("Start PIE: {e}"))?;
        let mut grab = self.editor.game_gets_mouse_control && !self.editor.simulating;
        let result = app.run(|event| {
            if matches!(event, Event::Paint) && std::mem::take(&mut grab) {
                session
                    .focus_game(self, &app.window)
                    .map_err(|e| format!("Initial game focus: {e}"))?;
            }
            drain(self);
            session.event(self, &app.window, options, event)
        });
        self.end_navigation()
            .map_err(|e| format!("Leave simulation: {e}"))?;
        session
            .player
            .restore(&mut self.editor.world)
            .map_err(|e| format!("Restore PIE scene: {e}"))?;
        app.window
            .set_hand_cursor(false)
            .map_err(|e| format!("Restore editor cursor: {e}"))?;
        session.release().map_err(|e| format!("Stop PIE: {e}"))?;
        result.map_err(|e| format!("Play session: {e}"))?;
        Ok(self.editor.play_state == State::Idle)
    }
}
