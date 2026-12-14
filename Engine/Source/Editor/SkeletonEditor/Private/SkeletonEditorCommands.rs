use super::{EPersonaAction as Op, FSequencePreview};
use editor_widgets::{
    EPlaybackMode as Mode, ETransportControlWidgetType as Widget, STransportControl,
};
use slate::SCanvas;
use slate_core::{FText, Rect};

impl FSequencePreview {
    /// Resume in the selected direction or pause when the active direction is clicked again.
    pub(super) fn play(&mut self, direction: Mode) {
        self.last = None;
        if self.mode == direction {
            self.mode = Mode::Stopped;
            return;
        }
        let end = self.instance.last_frame() as f64;
        if end <= 0. {
            return;
        }
        if direction == Mode::PlayingReverse && self.frame <= 0. {
            self.seek(end)
        }
        if direction == Mode::PlayingForward && self.frame >= end {
            self.seek(0.)
        }
        self.mode = direction;
    }

    /// Advance signed animation time, preserving the terminal sample for non-looping playback.
    pub(super) fn advance(&mut self, delta: f64) {
        let end = self.instance.last_frame() as f64;
        if delta <= 0. || end <= 0. || self.mode == Mode::Stopped {
            return;
        }
        let amount = self.instance.advance(delta);
        let next = if self.mode == Mode::PlayingReverse {
            self.frame - amount
        } else {
            self.frame + amount
        };
        if !self.looping && (next >= end || next <= 0.) {
            self.seek(next.clamp(0., end));
        } else {
            self.frame = next.rem_euclid(end);
            self.dirty = true;
        }
    }

    /// Step through whole keys without wrapping past a stopped range boundary.
    pub(super) fn step(&mut self, n: i32) {
        let end = self.instance.last_frame() as f64;
        let frame = self.frame.round() + f64::from(n);
        self.seek(if self.looping {
            frame.rem_euclid(end + 1.)
        } else {
            frame.clamp(0., end)
        });
    }

    /// Present native playback commands in their transport order.
    pub(super) fn transport<A: Copy>(&self, ui: &mut SCanvas<A>, rect: Rect, action: fn(Op) -> A) {
        let controls = [
            Widget::BackwardEnd,
            Widget::BackwardStep,
            Widget::Reverse,
            Widget::Forward,
            Widget::ForwardStep,
            Widget::ForwardEnd,
            Widget::Loop,
        ];
        let transport = STransportControl {
            mode: self.mode,
            looping: self.looping,
        };
        transport.paint(ui, rect, &controls, |widget| {
            action(match widget {
                Widget::BackwardEnd => Op::Scrub(0),
                Widget::BackwardStep => Op::Pose(-1),
                Widget::Reverse => Op::Reverse,
                Widget::Forward => Op::Play,
                Widget::ForwardStep => Op::Pose(1),
                Widget::ForwardEnd => Op::Scrub(100),
                Widget::Loop => Op::Loop,
            })
        });
    }
}

/// Draw pose navigation on skeletons without an animation clock.
pub(super) fn poses<A: Copy>(ui: &mut SCanvas<A>, row: Rect, action: fn(Op) -> A) -> Rect {
    let width = row.height().min(row.width() / 3);
    let label = Rect::new(row.min.x + width, row.min.y, row.max.x - width, row.max.y);
    ui.legend_button(
        Rect::new(row.min.x, row.min.y, label.min.x, row.max.y),
        "Animation.Backward_Step",
        action(Op::Pose(-1)),
        false,
        || FText::by_key("STransportControl", "ToPrevious", "To Previous").to_string(),
    );
    ui.legend_button(
        Rect::new(label.max.x, row.min.y, row.max.x, row.max.y),
        "Animation.Forward_Step",
        action(Op::Pose(1)),
        false,
        || FText::by_key("STransportControl", "ToNext", "To Next").to_string(),
    );
    label
}

/// Arrange camera, zoom and display commands with the current pose's viewport.
pub(super) fn viewport<A: Copy>(
    ui: &mut SCanvas<A>,
    rect: Rect,
    mesh: Option<bool>,
    action: fn(Op) -> A,
) {
    let camera = "UICommands.EditorViewportClient";
    let graph = "UICommands.GraphEditorCommands";
    let controls = [
        (
            "Icons.ArrowLeft",
            Op::Orbit(-15, 0),
            camera,
            "RotateLeft",
            "Rotate Left",
        ),
        (
            "Icons.ArrowRight",
            Op::Orbit(15, 0),
            camera,
            "RotateRight",
            "Rotate Right",
        ),
        (
            "Icons.ArrowUp",
            Op::Orbit(0, 15),
            camera,
            "RotateUp",
            "Rotate Up",
        ),
        (
            "Icons.ArrowDown",
            Op::Orbit(0, -15),
            camera,
            "RotateDown",
            "Rotate Down",
        ),
        ("Icons.Minus", Op::Zoom(-1), graph, "ZoomOut", "Zoom Out"),
        ("Icons.Plus", Op::Zoom(1), graph, "ZoomIn", "Zoom In"),
        (
            "Icons.Refresh",
            Op::Reset,
            "GenericCommands",
            "Reset",
            "Reset View",
        ),
        (
            "SkeletonTree.Bone",
            Op::ToggleMesh,
            "UICommands.ControlRigHierarchyCommands",
            "ShowBones",
            "Show Bones",
        ),
    ];
    let count = controls.len() - usize::from(mesh.is_none());
    let x = |n: usize| rect.min.x + rect.width() * n as i32 / count as i32;
    for (i, &(brush, op, namespace, key, caption)) in controls[..count].iter().enumerate() {
        let slot = Rect::new(x(i), rect.min.y, x(i + 1), rect.max.y);
        ui.legend_button(
            slot,
            brush,
            action(op),
            op == Op::ToggleMesh && mesh == Some(false),
            || FText::by_key(namespace, key, caption).to_string(),
        );
    }
}
