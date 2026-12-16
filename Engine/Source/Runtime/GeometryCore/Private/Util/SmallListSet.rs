/// Pooled compact set of small integer lists matching UE 6 FSmallListSet (block size 8 + spill linked list).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSmallListSet {
    list_heads: Vec<i32>,
    list_blocks: Vec<i32>,
    free_blocks: Vec<i32>,
    allocated_count: usize,
    linked_list_elements: Vec<i32>,
    free_head_index: i32,
}

impl FSmallListSet {
    pub const NULL_VALUE: i32 = -1;
    pub const BLOCK_SIZE: usize = 8;
    const BLOCK_STRIDE: usize = Self::BLOCK_SIZE + 2;
    const BLOCK_LIST_OFFSET: usize = Self::BLOCK_SIZE + 1;

    /// Construct an empty FSmallListSet with sentinel free head.
    pub fn new() -> Self {
        Self {
            list_heads: Vec::new(),
            list_blocks: Vec::new(),
            free_blocks: Vec::new(),
            allocated_count: 0,
            linked_list_elements: Vec::new(),
            free_head_index: Self::NULL_VALUE,
        }
    }

    /// Return the total number of list slots.
    pub fn size(&self) -> usize {
        self.list_heads.len()
    }

    /// Resize the outer list table, filling newly created slots with `NULL_VALUE`.
    pub fn resize(&mut self, new_size: usize) {
        if new_size > self.list_heads.len() {
            self.list_heads.resize(new_size, Self::NULL_VALUE);
        } else {
            self.list_heads.truncate(new_size);
        }
    }

    /// Return true when a block is allocated for `list_index`.
    pub fn is_allocated(&self, list_index: usize) -> bool {
        self.list_heads
            .get(list_index)
            .is_some_and(|&head| head != Self::NULL_VALUE)
    }

    /// Allocate a block for `list_index` if not already allocated.
    pub fn allocate_at(&mut self, list_index: usize) {
        if list_index >= self.list_heads.len() {
            self.list_heads.resize(list_index + 1, Self::NULL_VALUE);
        }
        if self.list_heads[list_index] != Self::NULL_VALUE {
            return;
        }
        let block_ptr = if let Some(free) = self.free_blocks.pop() {
            free as usize
        } else {
            let ptr = self.list_blocks.len();
            self.list_blocks.resize(ptr + Self::BLOCK_STRIDE, 0);
            ptr
        };
        self.list_blocks[block_ptr] = 0;
        self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET] = Self::NULL_VALUE;
        self.list_heads[list_index] = block_ptr as i32;
        self.allocated_count += 1;
    }

    /// Insert `val` into list `list_index`, spilling to the linked list when the inline block is full.
    pub fn insert(&mut self, list_index: usize, val: i32) {
        self.allocate_at(list_index);
        let block_ptr = self.list_heads[list_index] as usize;
        let count = self.list_blocks[block_ptr] as usize;
        if count < Self::BLOCK_SIZE {
            self.list_blocks[block_ptr + 1 + count] = val;
        } else {
            let old_head = self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET];
            let node = self.alloc_link_node(val, old_head);
            self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET] = node;
        }
        self.list_blocks[block_ptr] = (count + 1) as i32;
    }

    /// Remove the first occurrence of `val` from list `list_index`, returning true if removed.
    pub fn remove(&mut self, list_index: usize, val: i32) -> bool {
        if !self.is_allocated(list_index) {
            return false;
        }
        let block_ptr = self.list_heads[list_index] as usize;
        let count = self.list_blocks[block_ptr] as usize;
        let inline_n = count.min(Self::BLOCK_SIZE);
        for i in 0..inline_n {
            if self.list_blocks[block_ptr + 1 + i] == val {
                if count <= Self::BLOCK_SIZE {
                    self.list_blocks[block_ptr + 1 + i] = self.list_blocks[block_ptr + inline_n];
                } else {
                    let spill_head = self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET] as usize;
                    let spill_val = self.linked_list_elements[spill_head];
                    let spill_next = self.linked_list_elements[spill_head + 1];
                    self.list_blocks[block_ptr + 1 + i] = spill_val;
                    self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET] = spill_next;
                    self.free_link_node(spill_head as i32);
                }
                self.list_blocks[block_ptr] = (count - 1) as i32;
                return true;
            }
        }
        let mut prev = Self::NULL_VALUE;
        let mut cur = self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET];
        while cur != Self::NULL_VALUE {
            let c = cur as usize;
            let next = self.linked_list_elements[c + 1];
            if self.linked_list_elements[c] == val {
                if prev == Self::NULL_VALUE {
                    self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET] = next;
                } else {
                    self.linked_list_elements[prev as usize + 1] = next;
                }
                self.free_link_node(cur);
                self.list_blocks[block_ptr] = (count - 1) as i32;
                return true;
            }
            prev = cur;
            cur = next;
        }
        false
    }

    /// Return the number of elements stored in list `list_index`.
    pub fn get_count(&self, list_index: usize) -> usize {
        if !self.is_allocated(list_index) {
            return 0;
        }
        let block_ptr = self.list_heads[list_index] as usize;
        self.list_blocks[block_ptr].max(0) as usize
    }

    /// Return true when list `list_index` contains `val`.
    pub fn contains(&self, list_index: usize, val: i32) -> bool {
        self.values(list_index).contains(&val)
    }

    /// Collect all values currently stored in list `list_index`.
    pub fn values(&self, list_index: usize) -> Vec<i32> {
        if !self.is_allocated(list_index) {
            return Vec::new();
        }
        let block_ptr = self.list_heads[list_index] as usize;
        let count = self.list_blocks[block_ptr].max(0) as usize;
        let mut out = Vec::with_capacity(count);
        let inline_n = count.min(Self::BLOCK_SIZE);
        for i in 0..inline_n {
            out.push(self.list_blocks[block_ptr + 1 + i]);
        }
        let mut cur = self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET];
        while cur != Self::NULL_VALUE {
            let c = cur as usize;
            out.push(self.linked_list_elements[c]);
            cur = self.linked_list_elements[c + 1];
        }
        out
    }

    /// Clear all elements in `list_index`, returning spill nodes to the free list.
    pub fn clear(&mut self, list_index: usize) {
        if !self.is_allocated(list_index) {
            return;
        }
        let block_ptr = self.list_heads[list_index] as usize;
        let mut cur = self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET];
        while cur != Self::NULL_VALUE {
            let next = self.linked_list_elements[cur as usize + 1];
            self.free_link_node(cur);
            cur = next;
        }
        self.list_blocks[block_ptr] = 0;
        self.list_blocks[block_ptr + Self::BLOCK_LIST_OFFSET] = Self::NULL_VALUE;
    }

    /// Allocate a spill linked-list node `[val, next]`.
    fn alloc_link_node(&mut self, val: i32, next: i32) -> i32 {
        if self.free_head_index != Self::NULL_VALUE {
            let ptr = self.free_head_index as usize;
            self.free_head_index = self.linked_list_elements[ptr + 1];
            self.linked_list_elements[ptr] = val;
            self.linked_list_elements[ptr + 1] = next;
            ptr as i32
        } else {
            let ptr = self.linked_list_elements.len();
            self.linked_list_elements.push(val);
            self.linked_list_elements.push(next);
            ptr as i32
        }
    }

    /// Push a spill node back onto the free list.
    fn free_link_node(&mut self, node: i32) {
        let ptr = node as usize;
        self.linked_list_elements[ptr + 1] = self.free_head_index;
        self.free_head_index = node;
    }
}
