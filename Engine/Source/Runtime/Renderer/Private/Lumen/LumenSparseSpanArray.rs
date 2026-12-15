use std::ops::Range;
use ue_engine::span_allocator::FSpanAllocator;

pub struct TSparseSpanArray<T> {
    allocator: FSpanAllocator,
    elements: Vec<Option<T>>,
}

impl<T> Default for TSparseSpanArray<T> {
    /// Keep live offsets stable when other allocations leave holes.
    fn default() -> Self {
        Self {
            allocator: FSpanAllocator::default(),
            elements: Vec::new(),
        }
    }
}

impl<T> TSparseSpanArray<T> {
    /// Count the addressable slots including any unallocated internal ranges.
    pub fn num(&self) -> usize {
        self.allocator.max_size()
    }

    /// Count occupied elements without scanning the table.
    pub fn allocated_count(&self) -> usize {
        self.allocator.allocated_count()
    }

    /// Initialize consecutive slots using local indices in increasing order.
    pub fn add_span(
        &mut self,
        count: usize,
        mut init: impl FnMut(usize) -> T,
    ) -> Result<Range<usize>, String> {
        let span = self
            .allocator
            .allocate(count)
            .map_err(|e| format!("Allocate sparse range of length {count}: {e}"))?;
        if self.elements.len() < self.num() {
            self.elements.resize_with(self.num(), || None);
        }
        for (local, slot) in self.elements[span.clone()].iter_mut().enumerate() {
            debug_assert!(slot.is_none());
            *slot = Some(init(local));
        }
        Ok(span)
    }

    /// Release a fully populated span and defer coalescing until the next search.
    pub fn remove_span(&mut self, span: Range<usize>) -> Result<(), String> {
        if span.end > self.num()
            || span.is_empty()
            || self.elements[span.clone()].iter().any(Option::is_none)
        {
            return Err(format!("Unallocated sparse range {span:?}"));
        }
        self.allocator
            .free(span.clone())
            .map_err(|e| format!("Free sparse range {span:?}: {e}"))?;
        self.elements[span].fill_with(|| None);
        Ok(())
    }

    /// Coalesce holes without moving surviving values.
    pub fn consolidate(&mut self) {
        self.allocator.consolidate();
        if self.elements.len() > self.num().saturating_mul(2) {
            self.elements.truncate(self.num());
        }
    }

    /// Read an occupied slot inside the current high-water mark.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.slots().get(index)?.as_ref()
    }

    /// Include vacant positions when serializing sparse GPU tables.
    pub fn slots(&self) -> &[Option<T>] {
        &self.elements[..self.num()]
    }
}
