/// Layout of the pinned ancestors preceding the scrollable rows of a linearized tree.
pub struct STreeView {
    pub pinned: Vec<Option<usize>>,
    pub first: usize,
}

impl STreeView {
    const MAX_PINNED: usize = 6;

    /// Keep the first scrollable item exposed when the ancestor chain fills the view.
    pub fn arrange<T>(
        items: &[T],
        start: usize,
        slots: usize,
        depth: impl Fn(&T) -> usize,
    ) -> Self {
        let limit = slots.saturating_sub(1).min(Self::MAX_PINNED);
        let count = items
            .iter()
            .skip(start)
            .take(limit + 1)
            .enumerate()
            .filter_map(|(n, item)| depth(item).checked_sub(n).map(|extra| (extra, n)))
            .min()
            .map_or(0, |(_, n)| n);
        let first = start + count;
        let mut pinned = Vec::with_capacity(count);
        if count > 0 {
            let mut level = depth(&items[first]);
            for i in (0..first).rev() {
                let parent = depth(&items[i]);
                if parent < level {
                    pinned.push(Some(i));
                    level = parent;
                    if level == 0 {
                        break;
                    }
                }
            }
            pinned.reverse();
            if pinned.len() > count {
                let closest = pinned.pop().flatten();
                pinned.truncate(count.saturating_sub(2));
                if count > 1 {
                    pinned.push(None);
                }
                pinned.push(closest);
            }
        }
        Self { pinned, first }
    }
}
