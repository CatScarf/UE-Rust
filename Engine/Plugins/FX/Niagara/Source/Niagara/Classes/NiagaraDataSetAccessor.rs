use crate::compiled_data::FNiagaraDataSetCompiledData;
use crate::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};

/// Convert IEEE 754 binary16 encoded bits into an `f32`.
pub fn load_half(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x03FF);

    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let mut shifted = mant;
        let mut exp_adjust: i32 = 127 - 15 + 1;
        while (shifted & 0x0400) == 0 {
            shifted <<= 1;
            exp_adjust -= 1;
        }
        let f_mant = (shifted & 0x03FF) << 13;
        return f32::from_bits(sign | ((exp_adjust as u32) << 23) | f_mant);
    }

    if exp == 0x1F {
        let nan_mant = if mant != 0 {
            mant << 13 | 0x0040_0000
        } else {
            0
        };
        return f32::from_bits(sign | 0x7F80_0000 | nan_mant);
    }

    let f_exp = (exp + (127 - 15)) << 23;
    let f_mant = mant << 13;
    f32::from_bits(sign | f_exp | f_mant)
}

/// Convert an `f32` into IEEE 754 binary16 encoded bits with round-to-nearest-even.
pub fn store_half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;

    if exp == 0xFF {
        return if mant != 0 {
            sign | 0x7E00
        } else {
            sign | 0x7C00
        };
    }

    let half_exp = exp - 127 + 15;
    if half_exp >= 0x1F {
        return sign | 0x7C00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let shifted = (mant | 0x0080_0000) >> (14 - half_exp);
        return sign | ((shifted + 1) >> 1) as u16;
    }

    let half_mant = (mant + 0x0000_1000) >> 13;
    if half_mant >= 0x0400 {
        return sign | (((half_exp as u16 + 1) << 10) & 0x7C00);
    }
    sign | ((half_exp as u16) << 10) | (half_mant as u16)
}

/// Canonical variable categories supported by Niagara dataset accessors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraAccessorKind {
    Float,
    Vec2,
    Vec3,
    Position,
    Vec4,
    Color,
    Quat,
    Int32,
    Bool,
}

/// Value type metadata trait corresponding to `FNiagaraDataSetAccessorTypeInfo<T>`.
pub trait FNiagaraDataSetAccessorTypeInfo: Sized + Copy {
    const NUM_ELEMENTS: usize;
    const SUPPORTS_HALF: bool;
    const SUPPORTS_ALTERNATE: bool;

    /// Check whether a dataset variable matches this value's primary float or int type.
    fn matches_primary(type_name: &str) -> bool;

    /// Check whether a dataset variable matches an alternate compatible float type.
    fn matches_alternate(type_name: &str) -> bool;

    /// Check whether a dataset variable matches a half-float type.
    fn matches_half(type_name: &str) -> bool;

    /// Construct a value from unpacked float elements.
    fn from_float_elements(elements: &[f32]) -> Self;

    /// Extract unpacked float elements from a value.
    fn into_float_elements(self, out: &mut [f32]);
}

impl FNiagaraDataSetAccessorTypeInfo for f32 {
    const NUM_ELEMENTS: usize = 1;
    const SUPPORTS_HALF: bool = true;
    const SUPPORTS_ALTERNATE: bool = false;

    fn matches_primary(type_name: &str) -> bool {
        type_name.is_empty() || matches!(type_name, "float" | "Float" | "FNiagaraFloat")
    }

    fn matches_alternate(_type_name: &str) -> bool {
        false
    }

    fn matches_half(type_name: &str) -> bool {
        type_name.is_empty() || matches!(type_name, "half" | "Half" | "FFloat16" | "FNiagaraHalf")
    }

    fn from_float_elements(elements: &[f32]) -> Self {
        elements[0]
    }

    fn into_float_elements(self, out: &mut [f32]) {
        out[0] = self;
    }
}

impl FNiagaraDataSetAccessorTypeInfo for [f32; 2] {
    const NUM_ELEMENTS: usize = 2;
    const SUPPORTS_HALF: bool = true;
    const SUPPORTS_ALTERNATE: bool = false;

    fn matches_primary(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(
                type_name,
                "Vector2D" | "Vec2" | "FVector2f" | "FVector2D" | "float" | "Float"
            )
    }

    fn matches_alternate(_type_name: &str) -> bool {
        false
    }

    fn matches_half(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(
                type_name,
                "HalfVec2" | "HalfVector2D" | "FNiagaraHalfVector2"
            )
    }

    fn from_float_elements(elements: &[f32]) -> Self {
        [elements[0], elements[1]]
    }

    fn into_float_elements(self, out: &mut [f32]) {
        out[0] = self[0];
        out[1] = self[1];
    }
}

impl FNiagaraDataSetAccessorTypeInfo for [f32; 3] {
    const NUM_ELEMENTS: usize = 3;
    const SUPPORTS_HALF: bool = true;
    const SUPPORTS_ALTERNATE: bool = true;

    fn matches_primary(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(
                type_name,
                "Vector"
                    | "Vec3"
                    | "FVector3f"
                    | "Position"
                    | "FNiagaraPosition"
                    | "float"
                    | "Float"
            )
    }

    fn matches_alternate(type_name: &str) -> bool {
        matches!(type_name, "Vector" | "Vec3" | "FVector3f" | "Position")
    }

    fn matches_half(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(type_name, "HalfVec3" | "HalfVector" | "FNiagaraHalfVector3")
    }

    fn from_float_elements(elements: &[f32]) -> Self {
        [elements[0], elements[1], elements[2]]
    }

    fn into_float_elements(self, out: &mut [f32]) {
        out[0] = self[0];
        out[1] = self[1];
        out[2] = self[2];
    }
}

impl FNiagaraDataSetAccessorTypeInfo for [f32; 4] {
    const NUM_ELEMENTS: usize = 4;
    const SUPPORTS_HALF: bool = true;
    const SUPPORTS_ALTERNATE: bool = false;

    fn matches_primary(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(
                type_name,
                "Vector4"
                    | "Vec4"
                    | "FVector4f"
                    | "LinearColor"
                    | "Color"
                    | "Quat"
                    | "FQuat4f"
                    | "float"
                    | "Float"
            )
    }

    fn matches_alternate(_type_name: &str) -> bool {
        false
    }

    fn matches_half(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(
                type_name,
                "HalfVec4" | "HalfVector4" | "HalfColor" | "FNiagaraHalfVector4"
            )
    }

    fn from_float_elements(elements: &[f32]) -> Self {
        [elements[0], elements[1], elements[2], elements[3]]
    }

    fn into_float_elements(self, out: &mut [f32]) {
        out[0] = self[0];
        out[1] = self[1];
        out[2] = self[2];
        out[3] = self[3];
    }
}

/// Runtime reader for float or half-precision Niagara particle attributes.
#[derive(Clone)]
pub struct FNiagaraDataSetReaderFloat<'a, T> {
    buffer: Option<&'a FNiagaraDataBuffer>,
    b_is_float: bool,
    component_index: i32,
    _marker: core::marker::PhantomData<T>,
}

impl<T> Default for FNiagaraDataSetReaderFloat<'_, T> {
    fn default() -> Self {
        Self {
            buffer: None,
            b_is_float: true,
            component_index: -1,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<'a, T: FNiagaraDataSetAccessorTypeInfo> FNiagaraDataSetReaderFloat<'a, T> {
    /// Construct a reader targeting `component_index` in `buffer`.
    pub fn new(
        buffer: Option<&'a FNiagaraDataBuffer>,
        b_is_float: bool,
        component_index: i32,
    ) -> Self {
        let valid_buffer = buffer.filter(|_| component_index >= 0);
        Self {
            buffer: valid_buffer,
            b_is_float,
            component_index: if valid_buffer.is_some() {
                component_index
            } else {
                -1
            },
            _marker: core::marker::PhantomData,
        }
    }

    /// Return whether this reader points to a valid dataset component range.
    pub fn is_valid(&self) -> bool {
        self.buffer.is_some() && self.component_index >= 0
    }

    /// Read one attribute value at `index`, decoding half components if needed.
    pub fn get(&self, index: usize) -> Option<T> {
        let buffer = self.buffer?;
        if self.component_index < 0 || index >= buffer.get_num_instances() as usize {
            return None;
        }
        let base = self.component_index as usize;
        let mut elements = [0.0f32; 4];
        for (i, slot) in elements.iter_mut().take(T::NUM_ELEMENTS).enumerate() {
            *slot = if self.b_is_float || !T::SUPPORTS_HALF {
                let comp = buffer.get_float_component(base + i)?;
                f32::from_bits(*comp.get(index)?)
            } else {
                let comp = buffer.get_half_component(base + i)?;
                let raw = *comp.get(index)?;
                load_half((raw & 0xFFFF) as u16)
            };
        }
        Some(T::from_float_elements(&elements[..T::NUM_ELEMENTS]))
    }

    /// Read an attribute value at `index` or return `default` when invalid or out of range.
    pub fn get_safe(&self, index: usize, default: T) -> T {
        self.get(index).unwrap_or(default)
    }

    /// Compute the maximum value of one scalar component across all instances.
    pub fn get_max_element(&self, element_index: usize) -> f32 {
        let Some(buffer) = self.buffer else {
            return -f32::MAX;
        };
        if self.component_index < 0 || element_index >= T::NUM_ELEMENTS {
            return -f32::MAX;
        }
        let comp_idx = self.component_index as usize + element_index;
        let num_instances = buffer.get_num_instances() as usize;
        let mut max_val = -f32::MAX;
        if self.b_is_float || !T::SUPPORTS_HALF {
            if let Some(slice) = buffer.get_float_component(comp_idx) {
                for &word in slice.iter().take(num_instances) {
                    max_val = max_val.max(f32::from_bits(word));
                }
            }
        } else if let Some(slice) = buffer.get_half_component(comp_idx) {
            for &word in slice.iter().take(num_instances) {
                max_val = load_half((word & 0xFFFF) as u16).max(max_val);
            }
        }
        max_val
    }

    /// Compute the minimum and maximum of one scalar component across all instances.
    pub fn get_min_max_element(&self, element_index: usize) -> (f32, f32) {
        let Some(buffer) = self.buffer else {
            return (f32::MAX, -f32::MAX);
        };
        if self.component_index < 0 || element_index >= T::NUM_ELEMENTS {
            return (f32::MAX, -f32::MAX);
        }
        let comp_idx = self.component_index as usize + element_index;
        let num_instances = buffer.get_num_instances() as usize;
        let mut min_val = f32::MAX;
        let mut max_val = -f32::MAX;
        if self.b_is_float || !T::SUPPORTS_HALF {
            if let Some(slice) = buffer.get_float_component(comp_idx) {
                for &word in slice.iter().take(num_instances) {
                    let v = f32::from_bits(word);
                    min_val = min_val.min(v);
                    max_val = max_val.max(v);
                }
            }
        } else if let Some(slice) = buffer.get_half_component(comp_idx) {
            for &word in slice.iter().take(num_instances) {
                let v = load_half((word & 0xFFFF) as u16);
                min_val = v.min(min_val);
                max_val = v.max(max_val);
            }
        }
        (min_val, max_val)
    }

    /// Return per-component maxima across all instances.
    pub fn get_max(&self) -> T {
        let mut out = [0.0f32; 4];
        for (i, slot) in out.iter_mut().take(T::NUM_ELEMENTS).enumerate() {
            *slot = self.get_max_element(i);
        }
        T::from_float_elements(&out[..T::NUM_ELEMENTS])
    }

    /// Return per-component minima and maxima across all instances.
    pub fn get_min_max(&self) -> (T, T) {
        let mut mins = [0.0f32; 4];
        let mut maxs = [0.0f32; 4];
        for i in 0..T::NUM_ELEMENTS {
            let (lo, hi) = self.get_min_max_element(i);
            mins[i] = lo;
            maxs[i] = hi;
        }
        (
            T::from_float_elements(&mins[..T::NUM_ELEMENTS]),
            T::from_float_elements(&maxs[..T::NUM_ELEMENTS]),
        )
    }

    /// Return per-component maximum absolute magnitude across all instances.
    pub fn get_abs_max(&self) -> T {
        let mut out = [0.0f32; 4];
        for (i, slot) in out.iter_mut().take(T::NUM_ELEMENTS).enumerate() {
            let (lo, hi) = self.get_min_max_element(i);
            *slot = lo.abs().max(hi.abs());
        }
        T::from_float_elements(&out[..T::NUM_ELEMENTS])
    }
}

/// Compiled offset resolver for float or half particle attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDataSetAccessor<T> {
    b_is_float: bool,
    component_index: i32,
    _marker: core::marker::PhantomData<T>,
}

impl<T> Default for FNiagaraDataSetAccessor<T> {
    fn default() -> Self {
        Self {
            b_is_float: true,
            component_index: -1,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<T: FNiagaraDataSetAccessorTypeInfo> FNiagaraDataSetAccessor<T> {
    /// Resolve component location for `variable_name` inside compiled dataset metadata.
    pub fn init(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
        variable_name: &str,
    ) {
        self.b_is_float = true;
        self.component_index = -1;
        let Some(data) = compiled_data else {
            return;
        };
        let n = T::NUM_ELEMENTS as u32;
        for (idx, var) in data.variables.iter().enumerate() {
            let Some(layout) = data.variable_layouts.get(idx) else {
                continue;
            };
            if var.name == variable_name
                && layout.get_num_float_components() == n
                && T::matches_primary(&var.type_name)
            {
                self.b_is_float = true;
                self.component_index = layout.get_float_component_start() as i32;
                return;
            }
        }
        if T::SUPPORTS_ALTERNATE {
            for (idx, var) in data.variables.iter().enumerate() {
                let Some(layout) = data.variable_layouts.get(idx) else {
                    continue;
                };
                if var.name == variable_name
                    && layout.get_num_float_components() == n
                    && T::matches_alternate(&var.type_name)
                {
                    self.b_is_float = true;
                    self.component_index = layout.get_float_component_start() as i32;
                    return;
                }
            }
        }
        if T::SUPPORTS_HALF {
            for (idx, var) in data.variables.iter().enumerate() {
                let Some(layout) = data.variable_layouts.get(idx) else {
                    continue;
                };
                if var.name == variable_name
                    && layout.get_num_half_components() == n
                    && (T::matches_half(&var.type_name) || T::matches_primary(&var.type_name))
                {
                    self.b_is_float = false;
                    self.component_index = layout.get_half_component_start() as i32;
                    return;
                }
            }
        }
    }

    /// Return whether a matching attribute was found in the compiled dataset.
    pub fn is_valid(&self) -> bool {
        self.component_index >= 0
    }

    /// Return whether the resolved attribute uses 32-bit floats (`false` means binary16 half).
    pub fn is_float(&self) -> bool {
        self.b_is_float
    }

    /// Return the resolved start component index or `-1` when unbound.
    pub fn component_index(&self) -> i32 {
        self.component_index
    }

    /// Create a bound reader against a dataset buffer.
    pub fn get_reader<'a>(
        &self,
        buffer: Option<&'a FNiagaraDataBuffer>,
    ) -> FNiagaraDataSetReaderFloat<'a, T> {
        FNiagaraDataSetReaderFloat::new(buffer, self.b_is_float, self.component_index)
    }

    /// Create a bound reader against the active simulation buffer of a dataset.
    pub fn get_dataset_reader<'a>(
        &self,
        data_set: &'a FNiagaraDataSet,
    ) -> FNiagaraDataSetReaderFloat<'a, T> {
        FNiagaraDataSetReaderFloat::new(
            data_set.get_current_data(),
            self.b_is_float,
            self.component_index,
        )
    }
}

/// Value type metadata for int32/bool/ID Niagara dataset accessors.
pub trait FNiagaraDataSetInt32TypeInfo: Sized + Copy {
    const NUM_ELEMENTS: usize;

    /// Check whether a variable type matches this integer representation.
    fn matches_int_type(type_name: &str) -> bool;

    /// Construct from unpacked `i32` components.
    fn from_int_elements(elements: &[i32]) -> Self;
}

impl FNiagaraDataSetInt32TypeInfo for i32 {
    const NUM_ELEMENTS: usize = 1;

    fn matches_int_type(type_name: &str) -> bool {
        type_name.is_empty() || matches!(type_name, "int" | "int32" | "Int32" | "FNiagaraInt32")
    }

    fn from_int_elements(elements: &[i32]) -> Self {
        elements[0]
    }
}

impl FNiagaraDataSetInt32TypeInfo for bool {
    const NUM_ELEMENTS: usize = 1;

    fn matches_int_type(type_name: &str) -> bool {
        type_name.is_empty()
            || matches!(
                type_name,
                "bool" | "Bool" | "FNiagaraBool" | "int" | "int32" | "Int32" | "FNiagaraInt32"
            )
    }

    fn from_int_elements(elements: &[i32]) -> Self {
        elements[0] != 0
    }
}

impl FNiagaraDataSetInt32TypeInfo for [i32; 2] {
    const NUM_ELEMENTS: usize = 2;

    fn matches_int_type(type_name: &str) -> bool {
        type_name.is_empty() || matches!(type_name, "ID" | "FNiagaraID")
    }

    fn from_int_elements(elements: &[i32]) -> Self {
        [elements[0], elements[1]]
    }
}

/// Runtime reader for integer Niagara particle attributes.
#[derive(Clone)]
pub struct FNiagaraDataSetReaderInt32<'a, T> {
    buffer: Option<&'a FNiagaraDataBuffer>,
    component_index: i32,
    _marker: core::marker::PhantomData<T>,
}

impl<T> Default for FNiagaraDataSetReaderInt32<'_, T> {
    fn default() -> Self {
        Self {
            buffer: None,
            component_index: -1,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<'a, T: FNiagaraDataSetInt32TypeInfo> FNiagaraDataSetReaderInt32<'a, T> {
    /// Construct an integer reader targeting `component_index` in `buffer`.
    pub fn new(buffer: Option<&'a FNiagaraDataBuffer>, component_index: i32) -> Self {
        let valid_buffer = buffer.filter(|_| component_index >= 0);
        Self {
            buffer: valid_buffer,
            component_index: if valid_buffer.is_some() {
                component_index
            } else {
                -1
            },
            _marker: core::marker::PhantomData,
        }
    }

    /// Return whether this reader points to a valid int32 component range.
    pub fn is_valid(&self) -> bool {
        self.buffer.is_some() && self.component_index >= 0
    }

    /// Read one integer attribute value at `index`.
    pub fn get(&self, index: usize) -> Option<T> {
        let buffer = self.buffer?;
        if self.component_index < 0 || index >= buffer.get_num_instances() as usize {
            return None;
        }
        let base = self.component_index as usize;
        let mut elements = [0i32; 2];
        for (i, slot) in elements.iter_mut().take(T::NUM_ELEMENTS).enumerate() {
            let comp = buffer.get_int32_component(base + i)?;
            *slot = *comp.get(index)? as i32;
        }
        Some(T::from_int_elements(&elements[..T::NUM_ELEMENTS]))
    }

    /// Read one integer attribute value at `index` or fall back to `default`.
    pub fn get_safe(&self, index: usize, default: T) -> T {
        self.get(index).unwrap_or(default)
    }
}

/// Compiled offset resolver for int32/bool/ID particle attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDataSetAccessorInt32<T> {
    component_index: i32,
    _marker: core::marker::PhantomData<T>,
}

impl<T> Default for FNiagaraDataSetAccessorInt32<T> {
    fn default() -> Self {
        Self {
            component_index: -1,
            _marker: core::marker::PhantomData,
        }
    }
}

impl<T: FNiagaraDataSetInt32TypeInfo> FNiagaraDataSetAccessorInt32<T> {
    /// Resolve component location for integer `variable_name` in compiled dataset metadata.
    pub fn init(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
        variable_name: &str,
    ) {
        self.component_index = -1;
        let Some(data) = compiled_data else {
            return;
        };
        let n = T::NUM_ELEMENTS as u32;
        for (idx, var) in data.variables.iter().enumerate() {
            let Some(layout) = data.variable_layouts.get(idx) else {
                continue;
            };
            if var.name == variable_name
                && layout.get_num_int32_components() == n
                && T::matches_int_type(&var.type_name)
            {
                self.component_index = layout.get_int32_component_start() as i32;
                return;
            }
        }
    }

    /// Return whether the integer attribute exists in the compiled dataset.
    pub fn is_valid(&self) -> bool {
        self.component_index >= 0
    }

    /// Return the start int32 component index or `-1` when unbound.
    pub fn component_index(&self) -> i32 {
        self.component_index
    }

    /// Create a bound integer reader against a dataset buffer.
    pub fn get_reader<'a>(
        &self,
        buffer: Option<&'a FNiagaraDataBuffer>,
    ) -> FNiagaraDataSetReaderInt32<'a, T> {
        FNiagaraDataSetReaderInt32::new(buffer, self.component_index)
    }

    /// Create a bound integer reader against the current buffer of a dataset.
    pub fn get_dataset_reader<'a>(
        &self,
        data_set: &'a FNiagaraDataSet,
    ) -> FNiagaraDataSetReaderInt32<'a, T> {
        FNiagaraDataSetReaderInt32::new(data_set.get_current_data(), self.component_index)
    }
}
