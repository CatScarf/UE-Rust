use std::ops::Range;

#[derive(Debug, Default)]
pub struct FSpanAllocator {
    grow_only: bool,
    allocated: usize,
    end: usize,
    peak: usize,
    first_non_empty: usize,
    free_spans: Vec<Range<usize>>,
    pending: Vec<Range<usize>>,
}

#[derive(Default, Debug, PartialEq)]
pub struct FSpanAllocatorStats {
    pub max_size: usize,
    pub current_max_size: usize,
    pub peak_max_size: usize,
    pub allocated_count: usize,
    pub num_free_spans: usize,
    pub num_pending_free_spans: usize,
    pub largest_hole: usize,
    pub smallest_hole: usize,
    pub free_count: usize,
    pub bookkeeping_bytes: usize,
    pub grow_only: bool,
    pub utilization: f32,
    pub external_fragmentation: f32,
}

impl FSpanAllocator {
    /// Retain the high-water mark when external storage cannot shrink.
    pub fn new(grow_only: bool) -> Self {
        Self {
            grow_only,
            ..Default::default()
        }
    }

    /// Include internal holes in the indexable range.
    pub fn max_size(&self) -> usize {
        if self.grow_only { self.peak } else { self.end }
    }

    /// Report active entries independently of the external storage limit.
    pub fn allocated_count(&self) -> usize {
        self.allocated
    }

    /// Find the first existing hole large enough to hold the complete span.
    fn search_free_list(&self, count: usize) -> Option<usize> {
        self.free_spans[self.first_non_empty..]
            .iter()
            .position(|span| span.len() >= count)
            .map(|offset| offset + self.first_non_empty)
    }

    /// Reuse old holes before making deferred frees available.
    pub fn allocate(&mut self, count: usize) -> Result<Range<usize>, String> {
        if count == 0 {
            return Err("Cannot allocate an empty span".into());
        }
        let mut slot = self.search_free_list(count);
        if slot.is_none() && !self.pending.is_empty() {
            self.consolidate();
            slot = self.search_free_list(count);
        }
        let start = if let Some(index) = slot {
            let span = &mut self.free_spans[index];
            let start = span.start;
            span.start += count;
            if index == self.first_non_empty && span.start == span.end {
                self.first_non_empty += 1;
            }
            start
        } else {
            let start = self.end;
            self.end = start
                .checked_add(count)
                .filter(|&n| n <= i32::MAX as usize)
                .ok_or_else(|| format!("Span limit exceeded by {count} elements at {start}"))?;
            self.peak = self.peak.max(self.end);
            start
        };
        self.allocated += count;
        Ok(start..start + count)
    }

    /// Check both consolidated and deferred lists before releasing a range.
    pub fn free(&mut self, range: Range<usize>) -> Result<(), String> {
        if range.is_empty() || range.end > self.end || range.len() > self.allocated {
            return Err(format!("Invalid span release {range:?} in 0..{}", self.end));
        }
        let overlaps = |span: &Range<usize>| {
            !span.is_empty() && span.start < range.end && range.start < span.end
        };
        let first = self
            .free_spans
            .partition_point(|span| span.end <= range.start);
        if self.free_spans[first..]
            .iter()
            .take_while(|span| span.start < range.end)
            .any(overlaps)
            || self.pending.iter().any(overlaps)
        {
            return Err(format!("Span {range:?} overlaps released storage"));
        }
        self.allocated -= range.len();
        self.pending.push(range);
        Ok(())
    }

    /// Join adjacent holes while walking both lists in increasing address order.
    pub fn consolidate(&mut self) {
        if self.pending.is_empty() && self.first_non_empty == 0 {
            return;
        }
        self.pending.sort_unstable_by_key(|r| r.start);
        let mut merged: Vec<Range<usize>> = Vec::with_capacity(self.free_spans.len());
        let mut old = self.free_spans.drain(..).peekable();
        let mut pending = self.pending.drain(..).peekable();
        loop {
            let range = match (old.peek(), pending.peek()) {
                (None, None) => break,
                (Some(a), Some(b)) if b.start < a.start => pending.next(),
                (Some(_), _) => old.next(),
                (None, Some(_)) => pending.next(),
            };
            let Some(range) = range else { break };
            if range.is_empty() {
                continue;
            }
            if let Some(last) = merged.last_mut()
                && last.end == range.start
            {
                last.end = range.end;
            } else {
                merged.push(range);
            }
        }
        drop(old);
        if let Some(tail) = merged.last()
            && tail.end == self.end
        {
            self.end = tail.start;
            merged.pop();
        }
        self.free_spans = merged;
        self.first_non_empty = 0;
    }

    /// Clear all span state while keeping the backing allocations reusable.
    pub fn reset(&mut self) {
        self.free_spans.clear();
        self.pending.clear();
        self.end = 0;
        self.peak = 0;
        self.allocated = 0;
        self.first_non_empty = 0;
    }
}

impl FSpanAllocator {
    /// Compute fragmentation without changing which ranges can be reused immediately.
    pub fn stats(&self) -> FSpanAllocatorStats {
        let free_count = self.end - self.allocated;
        let mut stats = FSpanAllocatorStats {
            max_size: self.max_size(),
            current_max_size: self.end,
            peak_max_size: self.peak,
            allocated_count: self.allocated,
            num_pending_free_spans: self.pending.len(),
            free_count,
            bookkeeping_bytes: (self.pending.capacity() + self.free_spans.capacity())
                * size_of::<Range<usize>>(),
            grow_only: self.grow_only,
            utilization: if self.end == 0 {
                1.
            } else {
                self.allocated as f32 / self.end as f32
            },
            ..Default::default()
        };
        let mut holes: Vec<_> = self
            .free_spans
            .iter()
            .chain(&self.pending)
            .filter(|hole| !hole.is_empty())
            .cloned()
            .collect();
        holes.sort_unstable_by_key(|hole| hole.start);
        let mut holes = holes.into_iter().peekable();
        while let Some(mut hole) = holes.next() {
            while let Some(next) = holes.next_if(|next| next.start <= hole.end) {
                hole.end = hole.end.max(next.end);
            }
            if stats.num_free_spans == 0 || hole.len() < stats.smallest_hole {
                stats.smallest_hole = hole.len();
            }
            stats.largest_hole = stats.largest_hole.max(hole.len());
            stats.num_free_spans += 1;
        }
        if free_count > 0 {
            stats.external_fragmentation = 1. - stats.largest_hole as f32 / free_count as f32;
        }
        stats
    }
}
