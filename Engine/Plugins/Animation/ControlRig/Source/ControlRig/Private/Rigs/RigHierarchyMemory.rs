/// Safe slab-backed fixed-lifetime block pool matching UE 6 FLocalBlockAllocator semantics.
#[derive(Debug, Clone)]
pub struct FLocalBlockAllocator {
    blocks: Vec<Vec<u8>>,
    block_live_counts: Vec<usize>,
    block_cursors: Vec<usize>,
    allocated_size: usize,
    total_live: usize,
}

impl Default for FLocalBlockAllocator {
    /// Construct an empty block allocator without reserving OS memory yet.
    fn default() -> Self {
        Self::new()
    }
}

impl FLocalBlockAllocator {
    pub const MIN_ALLOWED_BLOCK_SIZE: usize = 2048;
    pub const MAX_GROW_BLOCK_SIZE: usize = 16_384;
    pub const ALLOC_MIN_ALIGNMENT: usize = 8;
    pub const MAX_SUPPORTED_ALIGNMENT: usize = 16;

    /// Construct an empty allocator.
    pub fn new() -> Self {
        Self {
            blocks: Vec::new(),
            block_live_counts: Vec::new(),
            block_cursors: Vec::new(),
            allocated_size: 0,
            total_live: 0,
        }
    }

    /// Construct an allocator pre-reserving an initial block of at least `MIN_ALLOWED_BLOCK_SIZE`.
    pub fn with_initial_size(initial_block_size: usize) -> Self {
        let mut alloc = Self::new();
        alloc.allocate_block(initial_block_size.max(Self::MIN_ALLOWED_BLOCK_SIZE));
        alloc
    }

    /// Recycle existing blocks if total capacity covers `block_size`, else reallocate cleanly.
    pub fn reset(&mut self, block_size: usize) {
        if self.allocated_size >= block_size && !self.blocks.is_empty() {
            self.block_live_counts.fill(0);
            self.block_cursors.fill(0);
            self.total_live = 0;
            return;
        }
        self.empty(block_size.max(Self::MIN_ALLOWED_BLOCK_SIZE));
    }

    /// Release all blocks and reinitialize with a single block of `new_block_size` bytes.
    pub fn empty(&mut self, new_block_size: usize) {
        self.blocks.clear();
        self.block_live_counts.clear();
        self.block_cursors.clear();
        self.allocated_size = 0;
        self.total_live = 0;
        if new_block_size > 0 {
            self.allocate_block(new_block_size.max(Self::MIN_ALLOWED_BLOCK_SIZE));
        }
    }

    /// Reserve an aligned byte slice and return `(block_index, byte_offset)` handle.
    pub fn allocate(&mut self, num_bytes: usize, alignment: usize) -> (usize, usize) {
        let align = alignment.clamp(Self::ALLOC_MIN_ALIGNMENT, Self::MAX_SUPPORTED_ALIGNMENT);
        let required = num_bytes.max(1).div_ceil(align) * align;
        if let Some(last) = self.blocks.len().checked_sub(1) {
            let aligned = self.block_cursors[last].div_ceil(align) * align;
            if aligned + required <= self.blocks[last].len() {
                self.block_cursors[last] = aligned + required;
                self.block_live_counts[last] += 1;
                self.total_live += 1;
                return (last, aligned);
            }
        }
        let grow = (self.allocated_size / 8)
            .max(Self::MAX_GROW_BLOCK_SIZE)
            .max(required + align);
        let idx = self.allocate_block(grow);
        self.block_cursors[idx] = required;
        self.block_live_counts[idx] = 1;
        self.total_live += 1;
        (idx, 0)
    }

    /// Mark an allocation handle freed, decrementing block and total live counts.
    pub fn free(&mut self, block_index: usize) {
        if let Some(live) = self.block_live_counts.get_mut(block_index)
            && *live > 0
        {
            *live -= 1;
            self.total_live = self.total_live.saturating_sub(1);
            if *live == 0 {
                self.block_cursors[block_index] = 0;
            }
        }
    }

    /// Return total bytes reserved across all blocks.
    pub fn allocated_size(&self) -> usize {
        self.allocated_size
    }

    /// Return the number of allocated blocks.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Return the count of currently live allocations across all blocks.
    pub fn count_live_allocations(&self) -> usize {
        self.total_live
    }

    /// Append a new backing block and return its block index.
    fn allocate_block(&mut self, size: usize) -> usize {
        let idx = self.blocks.len();
        self.blocks.push(vec![0u8; size]);
        self.block_live_counts.push(0);
        self.block_cursors.push(0);
        self.allocated_size = self.allocated_size.saturating_add(size);
        idx
    }
}
