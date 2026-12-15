/// Fixed-size audio buffer slots carved from cache-line-aligned pages.
pub struct FAudioBufferSlotPages {
    slot_bytes: usize,
    slots_per_page: usize,
    next_slot_in_page: usize,
    num_carved: usize,
    pages: Vec<Vec<u8>>,
}

impl FAudioBufferSlotPages {
    /// Create page storage with a rounded slot size and page slot count.
    pub fn new(in_slot_bytes: usize, in_page_bytes: usize) -> Self {
        assert!(in_slot_bytes > 0, "A slot needs at least one byte");
        let slot_bytes = in_slot_bytes.max(1).next_multiple_of(16);
        let slots_per_page = (in_page_bytes / slot_bytes).clamp(1, 1 << 16);
        Self {
            slot_bytes,
            slots_per_page,
            next_slot_in_page: slots_per_page,
            num_carved: 0,
            pages: Vec::new(),
        }
    }

    /// Allocate one zeroed page outside the container lock.
    pub fn allocate_page(&self) -> Vec<u8> {
        vec![0; self.slot_bytes * self.slots_per_page]
    }

    /// Take ownership of one allocated page.
    pub fn add_page(&mut self, in_page: Vec<u8>) {
        assert!(!in_page.is_empty(), "Page must not be empty");
        assert!(
            self.pages.is_empty() || self.next_slot_in_page == self.slots_per_page,
            "Current page must be fully carved before adding another"
        );
        assert!(
            in_page.len() >= self.slot_bytes * self.slots_per_page,
            "Page is smaller than its expected slot storage"
        );
        self.pages.push(in_page);
        self.next_slot_in_page = 0;
    }

    /// Carve up to a number of slots, appending page-slot token indices.
    pub fn carve(&mut self, in_num_slots: i32, out_slots: &mut Vec<usize>) -> i32 {
        assert!(in_num_slots >= 0);
        if self.pages.is_empty() {
            return 0;
        }
        let available = self.slots_per_page - self.next_slot_in_page;
        let num_to_carve = (in_num_slots as usize).min(available);
        let page_index = self.pages.len() - 1;
        for _ in 0..num_to_carve {
            out_slots.push(page_index * self.slots_per_page + self.next_slot_in_page);
            self.next_slot_in_page += 1;
        }
        self.num_carved += num_to_carve;
        num_to_carve as i32
    }

    /// Free every page once all carved slots have been returned.
    pub fn trim(&mut self, in_num_slots_returned: i32) -> bool {
        if in_num_slots_returned < 0 || in_num_slots_returned as usize != self.num_carved {
            return false;
        }
        self.pages.clear();
        self.next_slot_in_page = self.slots_per_page;
        self.num_carved = 0;
        true
    }

    /// Return the rounded slot size in bytes.
    pub fn get_slot_bytes(&self) -> usize {
        self.slot_bytes
    }

    /// Return the number of slots in one page.
    pub fn get_slots_per_page(&self) -> usize {
        self.slots_per_page
    }

    /// Return the number of owned pages.
    pub fn get_num_pages(&self) -> usize {
        self.pages.len()
    }

    /// Return the number of carved slots.
    pub fn get_num_carved(&self) -> usize {
        self.num_carved
    }
}

/// Per-table stack of free slot tokens used on the rendering thread.
#[derive(Default)]
pub struct FAudioBufferSlotCache {
    slots: Vec<usize>,
}

impl FAudioBufferSlotCache {
    /// Create an empty slot cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Pop one free slot token from the top of the cache.
    pub fn pop(&mut self) -> Option<usize> {
        self.slots.pop()
    }

    /// Push one free slot token onto the cache.
    pub fn push(&mut self, in_slot: usize) {
        self.slots.push(in_slot);
    }

    /// Append slot tokens handed over in bulk.
    pub fn append(&mut self, in_slots: &[usize]) {
        self.slots.extend_from_slice(in_slots);
    }

    /// Move every token above a cap into an excess list.
    pub fn take_excess(&mut self, in_cap: usize, out_excess: &mut Vec<usize>) {
        let num_excess = self.slots.len().saturating_sub(in_cap);
        if num_excess == 0 {
            return;
        }
        out_excess.extend_from_slice(&self.slots[..num_excess]);
        self.slots.drain(..num_excess);
    }

    /// Move every token into an output list.
    pub fn take_all(&mut self, out_slots: &mut Vec<usize>) {
        out_slots.append(&mut self.slots);
    }

    /// Return the number of cached slot tokens.
    pub fn num(&self) -> usize {
        self.slots.len()
    }
}
