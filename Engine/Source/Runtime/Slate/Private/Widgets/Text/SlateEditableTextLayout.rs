use std::collections::VecDeque;

#[derive(Clone)]
struct FUndoState {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
}

#[derive(Default, Clone)]
pub(super) struct FSlateEditableTextLayout {
    states: VecDeque<FUndoState>,
    next: usize,
}

impl FSlateEditableTextLayout {
    const MAX_UNDO_LEVELS: usize = 99;

    /// Discard the redo branch before accepting another text transaction.
    pub fn push(&mut self, text: &str, cursor: usize, anchor: Option<usize>) {
        self.states.truncate(self.next);
        self.states.push_back(FUndoState {
            text: text.to_owned(),
            cursor,
            anchor,
        });
        if self.states.len() > Self::MAX_UNDO_LEVELS {
            self.states.pop_front();
        }
        self.next = self.states.len();
    }

    /// Exchange a stored state with the live buffer to retain the reverse operation.
    pub fn restore(
        &mut self,
        redo: bool,
        text: &mut String,
        cursor: &mut usize,
        anchor: &mut Option<usize>,
    ) -> bool {
        let index = if redo {
            self.next
        } else if self.next > 0 {
            self.next - 1
        } else {
            return false;
        };
        let Some(state) = self.states.get_mut(index) else {
            return false;
        };
        std::mem::swap(&mut state.text, text);
        std::mem::swap(&mut state.cursor, cursor);
        std::mem::swap(&mut state.anchor, anchor);
        self.next = index + usize::from(redo);
        true
    }
}
