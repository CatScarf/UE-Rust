use hashbrown::HashMap;

/// Typed scalar/vector column value stored inside a `FNiagaraDataTableRow`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FNiagaraDataTableValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
}

/// Single named row in a `UNiagaraDataTable`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataTableRow {
    pub row_name: String,
    pub columns: HashMap<String, FNiagaraDataTableValue>,
}

impl FNiagaraDataTableRow {
    /// Construct a named row with empty columns.
    pub fn new(row_name: impl Into<String>) -> Self {
        Self {
            row_name: row_name.into(),
            columns: HashMap::new(),
        }
    }

    /// Insert or overwrite a column value.
    pub fn set(&mut self, column: impl Into<String>, value: FNiagaraDataTableValue) {
        self.columns.insert(column.into(), value);
    }

    /// Read a column as `f32`, returning `None` if absent or mismatched.
    pub fn get_float(&self, column: &str) -> Option<f32> {
        match self.columns.get(column) {
            Some(FNiagaraDataTableValue::Float(v)) => Some(*v),
            _ => None,
        }
    }

    /// Read a column as `i32`, returning `None` if absent or mismatched.
    pub fn get_int(&self, column: &str) -> Option<i32> {
        match self.columns.get(column) {
            Some(FNiagaraDataTableValue::Int(v)) => Some(*v),
            _ => None,
        }
    }

    /// Read a column as `bool`, returning `None` if absent or mismatched.
    pub fn get_bool(&self, column: &str) -> Option<bool> {
        match self.columns.get(column) {
            Some(FNiagaraDataTableValue::Bool(v)) => Some(*v),
            _ => None,
        }
    }

    /// Read a column as `[f32; 3]`, returning `None` if absent or mismatched.
    pub fn get_vec3(&self, column: &str) -> Option<[f32; 3]> {
        match self.columns.get(column) {
            Some(FNiagaraDataTableValue::Vec3(v)) => Some(*v),
            _ => None,
        }
    }
}

/// In-memory table of named structured rows mirroring `UDataTable` for Niagara sampling.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataTable {
    pub name: String,
    pub rows: Vec<FNiagaraDataTableRow>,
}

impl UNiagaraDataTable {
    /// Construct an empty data table.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            rows: Vec::new(),
        }
    }

    /// Append a row to the table.
    pub fn add_row(&mut self, row: FNiagaraDataTableRow) {
        self.rows.push(row);
    }

    /// Find a row by its name.
    pub fn find_row(&self, row_name: &str) -> Option<&FNiagaraDataTableRow> {
        self.rows.iter().find(|r| r.row_name == row_name)
    }
}

/// Niagara Data Interface reading rows from a `UNiagaraDataTable` with optional row-name filtering.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceDataTable {
    pub data_table: Option<UNiagaraDataTable>,
    pub filtered_row_names: Vec<String>,
    pub object_parameter_binding: String,
    pub b_create_filtered_table: bool,
    resolved_rows: Vec<usize>,
}

impl Default for UNiagaraDataInterfaceDataTable {
    /// Construct a DataTable DI matching UE 6 defaults (`bCreateFilteredTable = true`).
    fn default() -> Self {
        Self {
            data_table: None,
            filtered_row_names: Vec::new(),
            object_parameter_binding: String::new(),
            b_create_filtered_table: true,
            resolved_rows: Vec::new(),
        }
    }
}

impl UNiagaraDataInterfaceDataTable {
    /// Build a DataTable DI bound to `table` and optional `filtered_row_names`.
    pub fn new(table: UNiagaraDataTable, filtered_row_names: Vec<String>) -> Self {
        let mut di = Self {
            data_table: Some(table),
            filtered_row_names,
            ..Default::default()
        };
        di.rebuild_row_mapping();
        di
    }

    /// Rebuild filtered row index mapping matching UE `UNiagaraDataInterfaceDataTable`.
    pub fn rebuild_row_mapping(&mut self) {
        self.resolved_rows.clear();
        let Some(table) = &self.data_table else {
            return;
        };
        if self.b_create_filtered_table && !self.filtered_row_names.is_empty() {
            for target in &self.filtered_row_names {
                if let Some(idx) = table.rows.iter().position(|r| &r.row_name == target) {
                    self.resolved_rows.push(idx);
                }
            }
        } else {
            self.resolved_rows = (0..table.rows.len()).collect();
        }
    }

    /// Return the number of accessible rows (filtered if enabled).
    pub fn get_num_rows(&self) -> i32 {
        self.resolved_rows.len() as i32
    }

    /// Look up a row by zero-based index into the active (filtered) table.
    pub fn get_row_by_index(&self, index: i32) -> Option<&FNiagaraDataTableRow> {
        if index < 0 {
            return None;
        }
        let table = self.data_table.as_ref()?;
        let &source_idx = self.resolved_rows.get(index as usize)?;
        table.rows.get(source_idx)
    }

    /// Look up a row by name within the active (filtered) table.
    pub fn get_row_by_name(&self, row_name: &str) -> Option<&FNiagaraDataTableRow> {
        let table = self.data_table.as_ref()?;
        for &source_idx in &self.resolved_rows {
            if let Some(row) = table.rows.get(source_idx)
                && row.row_name == row_name
            {
                return Some(row);
            }
        }
        None
    }

    /// Read a float column at `row_index`, returning `(b_valid, value)`.
    pub fn read_float_by_index(&self, row_index: i32, column: &str) -> (bool, f32) {
        match self
            .get_row_by_index(row_index)
            .and_then(|r| r.get_float(column))
        {
            Some(v) => (true, v),
            None => (false, 0.0),
        }
    }

    /// Read an integer column at `row_index`, returning `(b_valid, value)`.
    pub fn read_int_by_index(&self, row_index: i32, column: &str) -> (bool, i32) {
        match self
            .get_row_by_index(row_index)
            .and_then(|r| r.get_int(column))
        {
            Some(v) => (true, v),
            None => (false, 0),
        }
    }

    /// Read a 3D vector column at `row_index`, returning `(b_valid, value)`.
    pub fn read_vec3_by_index(&self, row_index: i32, column: &str) -> (bool, [f32; 3]) {
        match self
            .get_row_by_index(row_index)
            .and_then(|r| r.get_vec3(column))
        {
            Some(v) => (true, v),
            None => (false, [0.0; 3]),
        }
    }
}
