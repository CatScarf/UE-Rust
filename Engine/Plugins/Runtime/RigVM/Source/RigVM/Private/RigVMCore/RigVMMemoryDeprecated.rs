use crate::ERigVMMemoryType;

/// Legacy register element classification matching UE 6 ERigVMRegisterType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMRegisterType {
    Plain,
    String,
    Name,
    Struct,
    #[default]
    Invalid,
}

/// Legacy flat-buffer register descriptor matching UE 6 FRigVMRegister in RigVMMemoryDeprecated.h.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMDeprecatedRegister {
    pub register_type: ERigVMRegisterType,
    pub byte_index: u32,
    pub element_size: u16,
    pub element_count: u16,
    pub slice_count: u16,
    pub alignment_bytes: u8,
    pub trailing_bytes: u16,
    pub name: String,
    pub script_struct_index: i32,
    pub is_array: bool,
    pub is_dynamic: bool,
    pub base_cpp_type: String,
}

impl Default for FRigVMDeprecatedRegister {
    /// Construct an invalid sentinel deprecated register matching UE 6 constructor.
    fn default() -> Self {
        Self {
            register_type: ERigVMRegisterType::Invalid,
            byte_index: u32::MAX,
            element_size: 0,
            element_count: 0,
            slice_count: 1,
            alignment_bytes: 0,
            trailing_bytes: 0,
            name: String::new(),
            script_struct_index: -1,
            is_array: false,
            is_dynamic: false,
            base_cpp_type: String::new(),
        }
    }
}

impl FRigVMDeprecatedRegister {
    /// Return true when this register uses dynamic storage.
    pub const fn is_dynamic(&self) -> bool {
        self.is_dynamic
    }

    /// Return true when this register is a nested dynamic array.
    pub const fn is_nested_dynamic(&self) -> bool {
        self.is_dynamic && self.is_array
    }

    /// Return true when this register stores more than one element or is flagged as an array.
    pub const fn is_array(&self) -> bool {
        self.is_array || self.element_count > 1
    }

    /// Return the byte size of a single slice.
    pub const fn num_bytes_per_slice(&self) -> u32 {
        (self.element_count as u32) * (self.element_size as u32)
    }

    /// Return the byte size across all slices.
    pub const fn num_bytes_all_slices(&self) -> u32 {
        self.num_bytes_per_slice() * (self.slice_count as u32)
    }

    /// Return the total allocated bytes including leading alignment and trailing slack.
    pub const fn allocated_bytes(&self) -> u32 {
        self.num_bytes_all_slices() + (self.alignment_bytes as u32) + (self.trailing_bytes as u32)
    }

    /// Return the total element count across all slices.
    pub const fn total_element_count(&self) -> u32 {
        (self.element_count as u32) * (self.slice_count as u32)
    }

    /// Return the starting byte offset for a given slice index.
    pub const fn work_byte_index(&self, slice_index: u32) -> u64 {
        (self.byte_index as u64) + (slice_index as u64) * (self.num_bytes_per_slice() as u64)
    }

    /// Return the first allocated byte index before leading alignment padding.
    pub const fn first_allocated_byte(&self) -> u64 {
        (self.byte_index as u64).saturating_sub(self.alignment_bytes as u64)
    }
}

/// Legacy register sub-offset path matching UE 6 FRigVMRegisterOffset.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMRegisterOffset {
    pub segments: Vec<i32>,
    pub register_type: ERigVMRegisterType,
    pub cpp_type: String,
    pub array_index: i32,
    pub element_size: u16,
    pub cached_segment_path: String,
}

impl FRigVMRegisterOffset {
    /// Return true when the register offset carries a valid element type.
    pub const fn is_valid(&self) -> bool {
        !matches!(self.register_type, ERigVMRegisterType::Invalid)
    }

    /// Return true when any segment index is negative (marking array indirection in UE 6).
    pub fn contains_array_segment(&self) -> bool {
        self.segments.iter().any(|&seg| seg < 0)
    }
}

/// Legacy flat-byte memory container matching UE 6 FRigVMMemoryContainer.
#[derive(Debug, Clone)]
pub struct FRigVMMemoryContainer {
    pub use_name_map: bool,
    pub memory_type: ERigVMMemoryType,
    pub registers: Vec<FRigVMDeprecatedRegister>,
    pub register_offsets: Vec<FRigVMRegisterOffset>,
    pub data: Vec<u8>,
    pub script_structs: Vec<String>,
    pub total_allocated_bytes: usize,
}

impl Default for FRigVMMemoryContainer {
    /// Construct an empty legacy Work memory container.
    fn default() -> Self {
        Self::new(ERigVMMemoryType::Work)
    }
}

impl FRigVMMemoryContainer {
    /// Construct an empty legacy container for the given memory bank.
    pub fn new(memory_type: ERigVMMemoryType) -> Self {
        Self {
            use_name_map: false,
            memory_type,
            registers: Vec::new(),
            register_offsets: Vec::new(),
            data: Vec::new(),
            script_structs: Vec::new(),
            total_allocated_bytes: 0,
        }
    }

    /// Allocate an aligned plain register inside the flat byte buffer and return its index.
    pub fn add_plain_register(
        &mut self,
        name: impl Into<String>,
        cpp_type: impl Into<String>,
        element_size: u16,
        element_count: u16,
        alignment: usize,
    ) -> usize {
        let align = alignment.max(1);
        let current = self.data.len();
        let aligned = (current + align - 1) & !(align - 1);
        let pad = aligned - current;
        let payload = usize::from(element_size) * usize::from(element_count);
        self.data.resize(aligned + payload, 0);
        let reg_idx = self.registers.len();
        self.registers.push(FRigVMDeprecatedRegister {
            register_type: ERigVMRegisterType::Plain,
            byte_index: aligned as u32,
            element_size,
            element_count,
            slice_count: 1,
            alignment_bytes: pad as u8,
            trailing_bytes: 0,
            name: name.into(),
            script_struct_index: -1,
            is_array: element_count > 1,
            is_dynamic: false,
            base_cpp_type: cpp_type.into(),
        });
        self.total_allocated_bytes = self.data.len();
        reg_idx
    }

    /// Borrow the raw byte slice backing a plain register for a given slice index.
    pub fn register_bytes(&self, register_index: usize, slice_index: u32) -> Option<&[u8]> {
        let reg = self.registers.get(register_index)?;
        let start = usize::try_from(reg.work_byte_index(slice_index)).ok()?;
        let len = reg.num_bytes_per_slice() as usize;
        self.data.get(start..start.checked_add(len)?)
    }

    /// Borrow the mutable raw byte slice backing a plain register for a given slice index.
    pub fn register_bytes_mut(
        &mut self,
        register_index: usize,
        slice_index: u32,
    ) -> Option<&mut [u8]> {
        let reg = self.registers.get(register_index)?;
        let start = usize::try_from(reg.work_byte_index(slice_index)).ok()?;
        let len = reg.num_bytes_per_slice() as usize;
        let end = start.checked_add(len)?;
        self.data.get_mut(start..end)
    }

    /// Clear all legacy registers, offsets, and backing byte storage.
    pub fn reset(&mut self) {
        self.registers.clear();
        self.register_offsets.clear();
        self.data.clear();
        self.script_structs.clear();
        self.total_allocated_bytes = 0;
    }
}
