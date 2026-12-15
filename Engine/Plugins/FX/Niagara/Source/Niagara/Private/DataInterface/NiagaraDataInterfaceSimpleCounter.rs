use crate::vector_vm::FVectorVMExternalFunctionContext;
use std::sync::atomic::{AtomicI32, Ordering};

/// Atomic CPU counter state used by the simple counter VM functions.
#[derive(Debug, Default)]
pub struct FNDISimpleCounterInstanceData {
    counter: AtomicI32,
}

impl FNDISimpleCounterInstanceData {
    /// Create a counter initialized to the interface initial value.
    pub fn new(initial_value: i32) -> Self {
        Self {
            counter: AtomicI32::new(initial_value),
        }
    }

    /// Return the current counter value.
    pub fn get(&self) -> i32 {
        self.counter.load(Ordering::SeqCst)
    }

    /// Store a new counter value.
    pub fn set(&self, value: i32) {
        self.counter.store(value, Ordering::SeqCst);
    }

    /// Store a new value and return the previous counter value.
    pub fn exchange(&self, value: i32) -> i32 {
        self.counter.swap(value, Ordering::SeqCst)
    }

    /// Add a value and return the previous counter value.
    pub fn add(&self, value: i32) -> i32 {
        self.counter.fetch_add(value, Ordering::SeqCst)
    }

    /// Subtract a value and return the previous counter value.
    pub fn subtract(&self, value: i32) -> i32 {
        self.counter.fetch_sub(value, Ordering::SeqCst)
    }

    /// Increment the counter by one and return the previous value.
    pub fn increment(&self) -> i32 {
        self.counter.fetch_add(1, Ordering::SeqCst)
    }

    /// Decrement the counter by one and return the previous value.
    pub fn decrement(&self) -> i32 {
        self.counter.fetch_sub(1, Ordering::SeqCst)
    }
}

/// Thread-safe counter data interface with atomic CPU operations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceSimpleCounter {
    pub initial_value: i32,
}

impl FNiagaraDataInterfaceSimpleCounter {
    /// Create a counter interface with the default initial value.
    pub fn new() -> Self {
        Self::default()
    }

    /// Execute the Get VM function over the counter registers.
    pub fn vm_get(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_value = context.get_next_register();
        let value = instance_data.get() as u32;
        for instance_index in 0..context.get_num_instances() {
            out_value.set_u32(instance_index, value);
        }
    }

    /// Execute the Set VM function over the counter registers.
    pub fn vm_set(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let execute = context.get_next_register();
        let value = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            if execute.get_u32(instance_index) != 0 {
                instance_data.set(value.get_u32(instance_index) as i32);
            }
        }
    }

    /// Execute the Exchange VM function over the counter registers.
    pub fn vm_exchange(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let execute = context.get_next_register();
        let value = context.get_next_register();
        let out_previous = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            let previous = if execute.get_u32(instance_index) != 0 {
                instance_data.exchange(value.get_u32(instance_index) as i32)
            } else {
                instance_data.get()
            };
            out_previous.set_u32(instance_index, previous as u32);
        }
    }

    /// Execute the Add VM function over the counter registers.
    pub fn vm_add(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let execute = context.get_next_register();
        let value = context.get_next_register();
        let out_previous = context.get_next_register();
        let out_current = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            let amount = value.get_u32(instance_index) as i32;
            let (previous, current) = if execute.get_u32(instance_index) != 0 {
                let previous = instance_data.add(amount);
                (previous, previous.wrapping_add(amount))
            } else {
                let current = instance_data.get();
                (current, current)
            };
            out_previous.set_u32(instance_index, previous as u32);
            out_current.set_u32(instance_index, current as u32);
        }
    }

    /// Execute the Increment VM function over the counter registers.
    pub fn vm_increment(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let execute = context.get_next_register();
        let out_previous = context.get_next_register();
        let out_current = context.get_next_register();
        let num_instances = context.get_num_instances();
        if execute.is_uniform() {
            let should_increment = execute.get_u32(0) != 0;
            let mut previous = if should_increment {
                instance_data.add(num_instances as i32)
            } else {
                instance_data.get()
            };
            for instance_index in 0..num_instances {
                let current = previous.wrapping_add(i32::from(should_increment));
                out_previous.set_u32(instance_index, previous as u32);
                out_current.set_u32(instance_index, current as u32);
                previous = current;
            }
        } else {
            for instance_index in 0..num_instances {
                let (previous, current) = if execute.get_u32(instance_index) != 0 {
                    let previous = instance_data.increment();
                    (previous, previous.wrapping_add(1))
                } else {
                    let current = instance_data.get();
                    (current, current)
                };
                out_previous.set_u32(instance_index, previous as u32);
                out_current.set_u32(instance_index, current as u32);
            }
        }
    }

    /// Execute the Decrement VM function over the counter registers.
    pub fn vm_decrement(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let execute = context.get_next_register();
        let out_previous = context.get_next_register();
        let out_current = context.get_next_register();
        let num_instances = context.get_num_instances();
        if execute.is_uniform() {
            let should_decrement = execute.get_u32(0) != 0;
            let mut previous = if should_decrement {
                instance_data.subtract(num_instances as i32)
            } else {
                instance_data.get()
            };
            for instance_index in 0..num_instances {
                let current = previous.wrapping_sub(i32::from(should_decrement));
                out_previous.set_u32(instance_index, previous as u32);
                out_current.set_u32(instance_index, current as u32);
                previous = current;
            }
        } else {
            for instance_index in 0..num_instances {
                let (previous, current) = if execute.get_u32(instance_index) != 0 {
                    let previous = instance_data.decrement();
                    (previous, previous.wrapping_sub(1))
                } else {
                    let current = instance_data.get();
                    (current, current)
                };
                out_previous.set_u32(instance_index, previous as u32);
                out_current.set_u32(instance_index, current as u32);
            }
        }
    }

    /// Execute the deprecated GetNextValue VM function.
    pub fn get_next_value_deprecated(
        &self,
        instance_data: &FNDISimpleCounterInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_value = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            let value = instance_data.increment().wrapping_add(1);
            out_value.set_u32(instance_index, value as u32);
        }
    }

    /// Copy the counter configuration into another interface.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.initial_value = self.initial_value;
    }

    /// Return whether two counter configurations are identical.
    pub fn equals(&self, other: &Self) -> bool {
        self.initial_value == other.initial_value
    }
}
