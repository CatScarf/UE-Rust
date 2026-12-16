#[path = "VectorVMBridge.rs"]
pub mod bridge;
#[path = "../Public/VectorVMOptimizedProgram.rs"]
pub mod optimized_program;
#[path = "VectorVMOptimizer.rs"]
pub mod optimizer;
#[path = "VectorVMRuntime.rs"]
pub mod runtime;
#[path = "VectorVMTypes.rs"]
pub mod types;

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const VVM_FLAG_OPT_SAVE_INTERMEDIATE_STATE: u32 = 1 << 0;
pub const VVM_FLAG_OPT_OMIT_STATS: u32 = 1 << 1;
pub const VVM_FLAG_LARGE_SCRIPT: u32 = 1 << 2;
pub const VVM_FLAG_HAS_RAND_INSTRUCTION: u32 = 1 << 3;
pub const VVM_FLAG_DATA_MAP_CACHE_SETUP: u32 = 1 << 4;
pub const VVM_FLAG_DATA_MAP_CACHE_FAILED: u32 = 1 << 5;

/// Number of bits in one VM vector register.
pub const VECTOR_WIDTH: u32 = 128;
/// Number of bytes in one VM vector register.
pub const VECTOR_WIDTH_BYTES: u32 = 16;
/// Number of floats in one VM vector register.
pub const VECTOR_WIDTH_FLOATS: u32 = 4;

/// Base data types addressable by a VM register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EVectorVMBaseTypes {
    Float,
    Int,
    Bool,
    Num,
}

/// Location of one VM opcode operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EVectorVMOperandLocation {
    Register,
    Constant,
    Num,
}

/// Coarse classification used by the bytecode verifier and dispatcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EVectorVMOpCategory {
    Other,
    Op,
    Input,
    Output,
    IndexGen,
    ExtFnCall,
    Stat,
    RWBuffer,
}

macro_rules! vvm_ops {
    ($( $variant:ident => $category:ident, $inputs:expr, $outputs:expr ),+ $(,)?) => {
        /// Every VectorVM instruction in UE 6 opcode order.
        #[allow(non_camel_case_types)]
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum EVectorVMOp {
            $($variant),+,
            NumOpcodes,
        }

        /// Return the coarse category of an opcode.
        pub fn op_category(op: EVectorVMOp) -> EVectorVMOpCategory {
            match op {
                $(EVectorVMOp::$variant => EVectorVMOpCategory::$category),+,
                EVectorVMOp::NumOpcodes => EVectorVMOpCategory::Other,
            }
        }

        /// Return the declared input operand count of an opcode.
        pub fn op_num_inputs(op: EVectorVMOp) -> i32 {
            match op {
                $(EVectorVMOp::$variant => $inputs),+,
                EVectorVMOp::NumOpcodes => 0,
            }
        }

        /// Return the declared output operand count of an opcode.
        pub fn op_num_outputs(op: EVectorVMOp) -> i32 {
            match op {
                $(EVectorVMOp::$variant => $outputs),+,
                EVectorVMOp::NumOpcodes => 0,
            }
        }

        /// Return the opcode name used by disassembly and goldens.
        pub fn get_op_name(op: EVectorVMOp) -> &'static str {
            match op {
                $(EVectorVMOp::$variant => stringify!($variant)),+,
                EVectorVMOp::NumOpcodes => "",
            }
        }

        /// Convert a bytecode opcode byte into an opcode value.
        pub fn op_from_u8(value: u8) -> Option<EVectorVMOp> {
            let mut current = 0u8;
            $(
                if value == current {
                    return Some(EVectorVMOp::$variant);
                }
                current = current.wrapping_add(1);
            )+
            None
        }
    };
}

vvm_ops! {
    done => Other, 0, 0,
    add => Op, 2, 1,
    sub => Op, 2, 1,
    mul => Op, 2, 1,
    div => Op, 2, 1,
    mad => Op, 3, 1,
    lerp => Op, 3, 1,
    rcp => Op, 1, 1,
    rsq => Op, 1, 1,
    sqrt => Op, 1, 1,
    neg => Op, 1, 1,
    abs => Op, 1, 1,
    exp => Op, 1, 1,
    exp2 => Op, 1, 1,
    log => Op, 1, 1,
    log2 => Op, 1, 1,
    sin => Op, 1, 1,
    cos => Op, 1, 1,
    tan => Op, 1, 1,
    asin => Op, 1, 1,
    acos => Op, 1, 1,
    atan => Op, 1, 1,
    atan2 => Op, 2, 1,
    ceil => Op, 1, 1,
    floor => Op, 1, 1,
    fmod => Op, 2, 1,
    frac => Op, 1, 1,
    trunc => Op, 1, 1,
    clamp => Op, 3, 1,
    min => Op, 2, 1,
    max => Op, 2, 1,
    pow => Op, 2, 1,
    round => Op, 1, 1,
    sign => Op, 1, 1,
    step => Op, 2, 1,
    random => Op, 1, 1,
    noise => Op, 1, 1,
    cmplt => Op, 2, 1,
    cmple => Op, 2, 1,
    cmpgt => Op, 2, 1,
    cmpge => Op, 2, 1,
    cmpeq => Op, 2, 1,
    cmpneq => Op, 2, 1,
    select => Op, 3, 1,
    addi => Op, 2, 1,
    subi => Op, 2, 1,
    muli => Op, 2, 1,
    divi => Op, 2, 1,
    clampi => Op, 3, 1,
    mini => Op, 2, 1,
    maxi => Op, 2, 1,
    absi => Op, 1, 1,
    negi => Op, 1, 1,
    signi => Op, 1, 1,
    randomi => Op, 1, 1,
    cmplti => Op, 2, 1,
    cmplei => Op, 2, 1,
    cmpgti => Op, 2, 1,
    cmpgei => Op, 2, 1,
    cmpeqi => Op, 2, 1,
    cmpneqi => Op, 2, 1,
    bit_and => Op, 2, 1,
    bit_or => Op, 2, 1,
    bit_xor => Op, 2, 1,
    bit_not => Op, 1, 1,
    bit_lshift => Op, 2, 1,
    bit_rshift => Op, 2, 1,
    logic_and => Op, 2, 1,
    logic_or => Op, 2, 1,
    logic_xor => Op, 2, 1,
    logic_not => Op, 1, 1,
    f2i => Op, 1, 1,
    i2f => Op, 1, 1,
    f2b => Op, 1, 1,
    b2f => Op, 1, 1,
    i2b => Op, 1, 1,
    b2i => Op, 1, 1,
    inputdata_float => Input, 0, 0,
    inputdata_int32 => Input, 0, 0,
    inputdata_half => Input, 0, 0,
    inputdata_noadvance_float => Input, 0, 0,
    inputdata_noadvance_int32 => Input, 0, 0,
    inputdata_noadvance_half => Input, 0, 0,
    outputdata_float => Output, 0, 0,
    outputdata_int32 => Output, 0, 0,
    outputdata_half => Output, 0, 0,
    acquireindex => IndexGen, 1, 0,
    external_func_call => ExtFnCall, 0, 0,
    exec_index => Op, 1, 1,
    noise2D => Op, 2, 1,
    noise3D => Op, 3, 1,
    enter_stat_scope => Stat, 1, 0,
    exit_stat_scope => Stat, 0, 0,
    update_id => RWBuffer, 0, 0,
    acquire_id => RWBuffer, 1, 0,
    half_to_float => Op, 1, 1,
    fasi => Op, 1, 1,
    iasf => Op, 1, 1,
    exec_indexf => Op, 1, 1,
    exec_index_addi => Op, 1, 1,
    cmplt_select => Op, 4, 1,
    cmple_select => Op, 4, 1,
    cmpeq_select => Op, 4, 1,
    cmplti_select => Op, 4, 1,
    cmplei_select => Op, 4, 1,
    cmpeqi_select => Op, 4, 1,
    cmplt_logic_and => Op, 3, 1,
    cmple_logic_and => Op, 3, 1,
    cmpgt_logic_and => Op, 3, 1,
    cmpge_logic_and => Op, 3, 1,
    cmpeq_logic_and => Op, 3, 1,
    cmpne_logic_and => Op, 3, 1,
    cmplti_logic_and => Op, 3, 1,
    cmplei_logic_and => Op, 3, 1,
    cmpgti_logic_and => Op, 3, 1,
    cmpgei_logic_and => Op, 3, 1,
    cmpeqi_logic_and => Op, 3, 1,
    cmpnei_logic_and => Op, 3, 1,
    cmplt_logic_or => Op, 3, 1,
    cmple_logic_or => Op, 3, 1,
    cmpgt_logic_or => Op, 3, 1,
    cmpge_logic_or => Op, 3, 1,
    cmpeq_logic_or => Op, 3, 1,
    cmpne_logic_or => Op, 3, 1,
    cmplti_logic_or => Op, 3, 1,
    cmplei_logic_or => Op, 3, 1,
    cmpgti_logic_or => Op, 3, 1,
    cmpgei_logic_or => Op, 3, 1,
    cmpeqi_logic_or => Op, 3, 1,
    cmpnei_logic_or => Op, 3, 1,
    mad_add => Op, 4, 1,
    mad_sub0 => Op, 4, 1,
    mad_sub1 => Op, 4, 1,
    mad_mul => Op, 4, 1,
    mad_sqrt => Op, 3, 1,
    mad_mad0 => Op, 5, 1,
    mad_mad1 => Op, 5, 1,
    mul_mad0 => Op, 4, 1,
    mul_mad1 => Op, 4, 1,
    mul_add => Op, 3, 1,
    mul_sub0 => Op, 3, 1,
    mul_sub1 => Op, 3, 1,
    mul_mul => Op, 3, 1,
    mul_max => Op, 3, 1,
    mul_2x => Op, 2, 2,
    add_mad1 => Op, 4, 1,
    add_add => Op, 3, 1,
    sub_cmplt1 => Op, 3, 1,
    sub_neg => Op, 2, 1,
    sub_mul => Op, 3, 1,
    div_mad0 => Op, 4, 1,
    div_f2i => Op, 2, 1,
    div_mul => Op, 3, 1,
    muli_addi => Op, 3, 1,
    addi_bit_rshift => Op, 3, 1,
    addi_muli => Op, 3, 1,
    b2i_2x => Op, 1, 2,
    i2f_div0 => Op, 2, 1,
    i2f_div1 => Op, 2, 1,
    i2f_mul => Op, 2, 1,
    i2f_mad0 => Op, 3, 1,
    i2f_mad1 => Op, 3, 1,
    f2i_select1 => Op, 3, 1,
    f2i_maxi => Op, 2, 1,
    f2i_addi => Op, 2, 1,
    fmod_add => Op, 3, 1,
    bit_and_i2f => Op, 2, 1,
    bit_rshift_bit_and => Op, 3, 1,
    neg_cmplt => Op, 2, 1,
    bit_or_muli => Op, 3, 1,
    bit_lshift_bit_or => Op, 3, 1,
    random_add => Op, 2, 1,
    random_2x => Op, 1, 2,
    max_f2i => Op, 2, 1,
    select_mul => Op, 4, 1,
    select_add => Op, 4, 1,
    sin_cos => Op, 1, 2,
    outputdata_float_from_half => Output, 0, 0,
    outputdata_half_from_half => Output, 0, 0,
}

/// Return the total number of opcodes.
pub fn get_num_opcodes() -> u8 {
    EVectorVMOp::NumOpcodes as u8
}

/// Return the name of an operand location.
pub fn get_operand_location_name(location: EVectorVMOperandLocation) -> &'static str {
    match location {
        EVectorVMOperandLocation::Register => "Register",
        EVectorVMOperandLocation::Constant => "Constant",
        EVectorVMOperandLocation::Num => "Num",
    }
}

/// Build the 3-bit constant-operand mask for a source operand triple.
pub fn create_src_operand_mask(
    type0: EVectorVMOperandLocation,
    type1: EVectorVMOperandLocation,
    type2: EVectorVMOperandLocation,
) -> u8 {
    const OP0_CONST: u8 = 1 << 0;
    const OP1_CONST: u8 = 1 << 1;
    const OP2_CONST: u8 = 1 << 2;
    let mut mask = 0;
    if type0 == EVectorVMOperandLocation::Constant {
        mask |= OP0_CONST;
    }
    if type1 == EVectorVMOperandLocation::Constant {
        mask |= OP1_CONST;
    }
    if type2 == EVectorVMOperandLocation::Constant {
        mask |= OP2_CONST;
    }
    mask
}

/// Initialize the VectorVM module.
pub fn init() {
    static INITED: AtomicU32 = AtomicU32::new(0);
    let _ = INITED.swap(1, Ordering::Relaxed);
}

/// Shared user pointer passed to external VM functions.
pub type FVMUserPtr = Arc<Mutex<dyn Any + Send + Sync>>;

/// Callback invoked for one external function call.
pub type FVMExternalFunction =
    Arc<dyn Fn(&mut FVectorVMExternalFunctionContext) + Send + Sync + 'static>;

/// One constant buffer supplied to the VM at execution time.
#[derive(Clone, Debug, Default)]
pub struct FVectorVMConstantTable {
    pub data: Vec<u32>,
}

impl FVectorVMConstantTable {
    /// Create a constant table from 32-bit values.
    pub fn new(data: Vec<u32>) -> Self {
        Self { data }
    }

    /// Create a constant table from little-endian bytes, ignoring a partial trailing dword.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let dwords = bytes.len() / 4;
        let mut data = Vec::with_capacity(dwords);
        for index in 0..dwords {
            let offset = index * 4;
            data.push(u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]));
        }
        Self { data }
    }
}

/// Persistent ID state for one data set.
#[derive(Clone, Debug, Default)]
pub struct FDataSetIDTables {
    pub id_table: Vec<i32>,
    pub free_id_table: Vec<i32>,
    pub spawned_ids_table: Vec<i32>,
    pub num_free_ids: i32,
    pub num_spawned_ids: i32,
    pub max_used_id: i32,
    pub id_acquire_tag: i32,
}

/// Safe register view and persistent-ID state for one input/output data set.
#[derive(Clone, Debug, Default)]
pub struct FDataSetMeta {
    pub input_registers: Vec<Vec<u32>>,
    pub output_registers: Vec<Vec<u32>>,
    pub input_register_type_offsets: [u32; 3],
    pub output_register_type_offsets: [u32; 3],
    pub data_set_access_index: i32,
    pub instance_offset: i32,
    pub id_tables: Option<FDataSetIDTables>,
}

impl FDataSetMeta {
    /// Create a data set view from grouped input and output component buffers.
    pub fn new(
        input_registers: Vec<Vec<u32>>,
        output_registers: Vec<Vec<u32>>,
        input_register_type_offsets: [u32; 3],
        output_register_type_offsets: [u32; 3],
    ) -> Self {
        Self {
            input_registers,
            output_registers,
            input_register_type_offsets,
            output_register_type_offsets,
            data_set_access_index: -1,
            instance_offset: 0,
            id_tables: None,
        }
    }

    /// Reset the transient access index and instance offset.
    pub fn reset(&mut self) {
        self.data_set_access_index = -1;
        self.instance_offset = 0;
    }
}

/// One operand register exposed to an external VM function for the current chunk.
pub struct FVectorVMExternalRegister {
    data: Rc<RefCell<Vec<u32>>>,
    advance: bool,
}

impl FVectorVMExternalRegister {
    /// Create a handle to shared operand register storage.
    pub(crate) fn new(data: Rc<RefCell<Vec<u32>>>, advance: bool) -> Self {
        Self { data, advance }
    }

    /// Return whether the register holds one value for all instances.
    pub fn is_uniform(&self) -> bool {
        !self.advance
    }

    /// Read one 32-bit value for an instance.
    pub fn get_u32(&self, instance: usize) -> u32 {
        let data = self.data.borrow();
        if self.advance {
            data.get(instance).copied().unwrap_or(0)
        } else {
            data.first().copied().unwrap_or(0)
        }
    }

    /// Read one float for an instance.
    pub fn get_f32(&self, instance: usize) -> f32 {
        f32::from_bits(self.get_u32(instance))
    }

    /// Write one 32-bit value for an instance.
    pub fn set_u32(&self, instance: usize, value: u32) {
        let mut data = self.data.borrow_mut();
        let index = if self.advance { instance } else { 0 };
        if index < data.len() {
            data[index] = value;
        }
    }

    /// Write one float for an instance.
    pub fn set_f32(&self, instance: usize, value: f32) {
        self.set_u32(instance, value.to_bits());
    }

    /// Return the backing value count for this chunk.
    pub fn len(&self) -> usize {
        self.data.borrow().len()
    }

    /// Return whether the register has no backing values.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Shared state used by external functions invoked from the VM.
pub struct FVectorVMExternalFunctionContext {
    pub(crate) register_data: Vec<Rc<RefCell<Vec<u32>>>>,
    pub(crate) reg_inc: Vec<bool>,
    pub(crate) register_read_count: usize,
    pub start_instance: i32,
    pub num_instances: usize,
    pub num_loops: usize,
    pub per_instance_fn_instance_idx: i32,
    pub user_ptr_table: Vec<FVMUserPtr>,
    pub rand_stream: FVectorVMRandomStream,
    pub rand_counters: Rc<RefCell<Vec<i32>>>,
}

impl FVectorVMExternalFunctionContext {
    /// Create the context for one external function call.
    pub(crate) fn new(
        register_data: Vec<Rc<RefCell<Vec<u32>>>>,
        reg_inc: Vec<bool>,
        start_instance: i32,
        num_instances: usize,
        user_ptr_table: Vec<FVMUserPtr>,
        rand_stream: FVectorVMRandomStream,
        rand_counters: Rc<RefCell<Vec<i32>>>,
    ) -> Self {
        Self {
            register_data,
            reg_inc,
            register_read_count: 0,
            start_instance,
            num_instances,
            num_loops: num_instances.div_ceil(4),
            per_instance_fn_instance_idx: 0,
            user_ptr_table,
            rand_stream,
            rand_counters,
        }
    }

    /// Return the first global instance index processed by this call.
    pub fn get_start_instance(&self) -> i32 {
        self.start_instance
    }

    /// Return the number of instances processed by this call.
    pub fn get_num_instances(&self) -> usize {
        self.num_instances
    }

    /// Return the number of four-wide loops in this chunk.
    pub fn get_num_loops(&self) -> usize {
        self.num_loops
    }

    /// Take the next operand register in the order the program listed them.
    pub fn get_next_register(&mut self) -> FVectorVMExternalRegister {
        let index = self.register_read_count;
        self.register_read_count += 1;
        if let (Some(data), Some(advance)) =
            (self.register_data.get(index), self.reg_inc.get(index))
        {
            return FVectorVMExternalRegister::new(data.clone(), *advance);
        }
        FVectorVMExternalRegister::new(Rc::new(RefCell::new(vec![0])), false)
    }

    /// Return a shared user pointer by table index.
    pub fn get_user_ptr_table(&self, index: usize) -> Option<FVMUserPtr> {
        self.user_ptr_table.get(index).cloned()
    }

    /// Return a mutable reference to the external function random stream.
    pub fn get_rand_stream_mut(&mut self) -> &mut FVectorVMRandomStream {
        &mut self.rand_stream
    }

    /// Return lazily allocated per-instance random counters.
    pub fn get_rand_counters(&mut self) -> Rc<RefCell<Vec<i32>>> {
        {
            let mut counters = self.rand_counters.borrow_mut();
            if counters.is_empty() {
                counters.resize(self.num_instances, 0);
            }
        }
        self.rand_counters.clone()
    }
}

/// FRandomStream-compatible generator used by external VM functions.
#[derive(Clone, Copy, Debug, Default)]
pub struct FVectorVMRandomStream {
    initial_seed: i32,
    seed: u32,
}

impl FVectorVMRandomStream {
    /// Create a random stream from an initial seed.
    pub fn new(seed: i32) -> Self {
        let mut stream = Self::default();
        stream.initialize(seed);
        stream
    }

    /// Initialize the stream and its remembered initial seed.
    pub fn initialize(&mut self, seed: i32) {
        self.initial_seed = seed;
        self.seed = seed as u32;
    }

    /// Return the remembered initial seed.
    pub fn get_initial_seed(&self) -> i32 {
        self.initial_seed
    }

    /// Reset the stream to its initial seed.
    pub fn reset(&mut self) {
        self.seed = self.initial_seed as u32;
    }

    /// Generate a fresh time-derived seed and initialize the stream.
    pub fn generate_new_seed(&mut self) {
        static COUNTER: AtomicU32 = AtomicU32::new(0x9E37_79B9);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u32)
            .unwrap_or(0);
        let seed = time ^ COUNTER.fetch_add(0x9E37_79B9, Ordering::Relaxed);
        self.initialize(seed as i32);
    }

    /// Advance the LCG and return a fraction in [0, 1).
    pub fn get_fraction(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(196_314_165)
            .wrapping_add(907_633_515);
        let bits = 0x3F80_0000u32 | (self.seed >> 9);
        f32::from_bits(bits) - 1.0
    }

    /// Advance the LCG and return the unsigned integer state.
    pub fn get_unsigned_int(&mut self) -> u32 {
        self.get_fraction();
        self.seed
    }

    /// Advance and return an integer in [0, max).
    pub fn rand_range(&mut self, minimum: i32, maximum: i32) -> i32 {
        let span = maximum.wrapping_sub(minimum);
        if span <= 0 {
            return minimum;
        }
        self.get_fraction();
        minimum.wrapping_add((self.seed as i32) % span)
    }
}
