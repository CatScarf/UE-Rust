use super::{Tag, field, nested};
use core_uobject::package::FPackage;
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

pub(super) struct FNiagaraParameterStore<'a> {
    data: &'a [u8],
    offsets: BTreeMap<String, (String, usize)>,
}

impl<'a> FNiagaraParameterStore<'a> {
    /// Decode the variable name, tagged type definition and packed byte offset for each script input.
    pub fn read(pkg: &FPackage, script: &[Tag<'a>]) -> Result<Self, String> {
        let fields = nested(pkg, script, "RapidIterationParameters")
            .map_err(|e| format!("Rapid iteration data: {e}"))?;
        let buffer = field(&fields, "ParameterData")
            .map_err(|e| format!("Parameter bytes: {e}"))?
            .data;
        let mut ar = FArchive::new(buffer);
        let size = ar
            .count("ParameterData")
            .map_err(|e| format!("Store size: {e}"))?;
        let data = ar.take(size).map_err(|e| format!("Store bytes: {e}"))?;
        let table = field(&fields, "SortedParameterOffsets")
            .map_err(|e| format!("Variable table: {e}"))?
            .data;
        let mut ar = FArchive::new(table);
        let mut offsets = BTreeMap::new();
        let count = ar
            .count("variables")
            .map_err(|e| format!("Variable count: {e}"))?;
        for row in 0..count {
            let name = pkg
                .names
                .resolve(&mut ar)
                .map_err(|e| format!("Variable {row}: {e}"))?;
            let ty = Tag::fields(&mut ar, &pkg.names, pkg.summary.ue5)
                .map_err(|e| format!("{name} type: {e}"))?;
            let id = field(&ty, "ClassStructOrEnum")
                .map_err(|e| format!("{name}: {e}"))?
                .object_index()
                .map_err(|e| format!("{name} class: {e}"))?;
            let kind = pkg.object(id).map_err(|e| format!("Type of {name}: {e}"))?;
            let offset = ar
                .count("offset")
                .map_err(|e| format!("Offset for {name}: {e}"))?;
            if offset >= size
                || offsets
                    .insert(name.to_ascii_lowercase(), (kind.into(), offset))
                    .is_some()
            {
                return Err(format!("Invalid offset {offset} or duplicate {name}"));
            }
        }
        if ar.position != table.len() {
            return Err(format!("Unexpected variable bytes after {count} rows"));
        }
        Ok(Self { data, offsets })
    }

    /// Match the fully qualified module input and verify its native type before reading.
    fn bytes(&self, name: &str, expected: &str) -> Result<FArchive<'_>, String> {
        let (ty, offset) = self
            .offsets
            .get(&name.to_ascii_lowercase())
            .ok_or_else(|| format!("Missing parameter {name}"))?;
        if ty != expected {
            return Err(format!("{name} has type {ty}, expected {expected}"));
        }
        Ok(FArchive::new(&self.data[*offset..]))
    }

    /// Read a packed integer without interpreting its bits as a float.
    pub fn integer(&self, name: &str) -> Result<i32, String> {
        self.bytes(name, "NiagaraInt32")
            .map_err(|e| format!("Integer input: {e}"))?
            .i32(name)
            .map_err(|e| format!("Read {name}: {e}"))
    }

    /// Expand packed scalar and vector parameters into finite components.
    pub fn values<const N: usize>(&self, name: &str, ty: &str) -> Result<[f32; N], String> {
        let mut ar = self
            .bytes(name, ty)
            .map_err(|e| format!("Typed parameter: {e}"))?;
        let mut result = [0.; N];
        for v in &mut result {
            *v = f32::from_bits(ar.i32(name).map_err(|e| format!("{name} component: {e}"))? as u32);
            if !v.is_finite() {
                return Err(format!("Nonfinite {name}"));
            }
        }
        Ok(result)
    }

    /// Read one scalar rapid iteration input.
    pub fn scalar(&self, name: &str) -> Result<f32, String> {
        self.values::<1>(name, "NiagaraFloat")
            .map(|v| v[0])
            .map_err(|e| format!("Scalar input: {e}"))
    }
}
