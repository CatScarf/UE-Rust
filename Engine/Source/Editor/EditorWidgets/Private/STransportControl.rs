use slate::SCanvas;
use slate_core::{FText, Rect};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EPlaybackMode {
    Stopped,
    PlayingForward,
    PlayingReverse,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ETransportControlWidgetType {
    BackwardEnd,
    BackwardStep,
    Reverse,
    Forward,
    ForwardStep,
    ForwardEnd,
    Loop,
}

pub struct STransportControl {
    pub mode: EPlaybackMode,
    pub looping: bool,
}

impl STransportControl {
    /// Resolve state-dependent brush and localization names from the transport action.
    fn presentation(
        &self,
        control: ETransportControlWidgetType,
    ) -> (&'static str, &'static str, &'static str) {
        use ETransportControlWidgetType as Widget;
        match control {
            Widget::BackwardEnd => ("Animation.Backward_End", "ToFront", "To Front"),
            Widget::BackwardStep => ("Animation.Backward_Step", "ToPrevious", "To Previous"),
            Widget::Reverse if self.mode == EPlaybackMode::PlayingReverse => {
                ("Animation.Pause", "Pause", "Pause")
            }
            Widget::Reverse => ("Animation.Backward", "Reverse", "Reverse"),
            Widget::Forward if self.mode == EPlaybackMode::PlayingForward => {
                ("Animation.Pause", "Pause", "Pause")
            }
            Widget::Forward => ("Animation.Forward", "Play", "Play"),
            Widget::ForwardStep => ("Animation.Forward_Step", "ToNext", "To Next"),
            Widget::ForwardEnd => ("Animation.Forward_End", "ToEnd", "To End"),
            Widget::Loop if self.looping => ("Animation.Loop.Enabled", "Looping", "Looping"),
            Widget::Loop => ("Animation.Loop.Disabled", "NoLooping", "No Looping"),
        }
    }

    /// Size controls from the active style and the button's symmetric two-unit padding.
    pub fn desired_height() -> i32 {
        slate_core::app_style::FAppStyle::brush("Animation.Forward")
            .map_or(0, |image| image.size + 4)
    }

    /// Paint only the controls supported by the current animation editor.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        rect: Rect,
        controls: &[ETransportControlWidgetType],
        action: impl Fn(ETransportControlWidgetType) -> A,
    ) {
        if controls.is_empty() || rect.width() <= 0 || rect.height() <= 0 {
            return;
        }
        let count = controls.len() as i32;
        let width = (Self::desired_height() * count).min(rect.width());
        let start = rect.min.x + (rect.width() - width) / 2;
        let x = |i: i32| start + width * i / count;
        for (i, &control) in controls.iter().enumerate() {
            let (brush, key, source) = self.presentation(control);
            let i = i as i32;
            let slot = Rect::new(x(i), rect.min.y, x(i + 1), rect.max.y);
            ui.legend_button(slot, brush, action(control), false, || {
                FText::by_key("STransportControl", key, source).to_string()
            });
        }
    }
}
