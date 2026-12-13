use std::collections::BTreeSet;

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    /// Advance within the current field's declared extent.
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (bytes, tail) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| format!("Need {n} bytes, have {}", self.0.len()))?;
        self.0 = tail;
        Ok(bytes)
    }

    /// Consume a single field tag or integer prefix.
    fn byte(&mut self) -> Result<u8, String> {
        self.take(1)
            .map(|b| b[0])
            .map_err(|e| format!("Missing byte: {e}"))
    }

    /// Decode a prefix-length, big-endian unsigned integer.
    fn uint(&mut self) -> Result<u64, String> {
        let head = self.byte().map_err(|e| format!("VarUInt prefix: {e}"))?;
        let extra = head.leading_ones();
        let high = u64::from(head) & (255u64 >> (extra + 1));
        let tail = self
            .take(extra as usize)
            .map_err(|e| format!("VarUInt suffix: {e}"))?;
        Ok(tail.iter().fold(high, |v, b| (v << 8) | u64::from(*b)))
    }

    /// Borrow a length-delimited value without allocating from its encoded size.
    fn sized(&mut self) -> Result<&'a [u8], String> {
        let length = self.uint().map_err(|e| format!("Size prefix: {e}"))?;
        let n = usize::try_from(length)
            .map_err(|e| format!("Size {length} exceeds address space: {e}"))?;
        self.take(n).map_err(|e| format!("Truncated payload: {e}"))
    }

    /// Validate UTF-8 before exposing a name or string.
    fn string(&mut self) -> Result<&'a str, String> {
        let data = self.sized().map_err(|e| format!("String extent: {e}"))?;
        std::str::from_utf8(data).map_err(|e| format!("Invalid string encoding: {e}"))
    }

    /// Read an optional name and the payload described by a local or shared type.
    fn field(&mut self, shared: Option<u8>, depth: usize) -> Result<FCbFieldView<'a>, String> {
        if depth > 64 {
            return Err("Compact binary nesting exceeds 64 levels".into());
        }
        let tag = match shared {
            Some(tag) => tag,
            None => self.byte().map_err(|e| format!("Field type: {e}"))?,
        };
        let name = if tag & 0x80 != 0 {
            Some(self.string().map_err(|e| format!("Field name: {e}"))?)
        } else {
            None
        };
        let kind = tag & 0x7f;
        let start = self.0;
        let bytes = match kind {
            1 | 12 | 13 => &start[..0],
            2..=7 | 30 | 31 => self
                .sized()
                .map_err(|e| format!("Field {name:?} length: {e}"))?,
            8 | 9 => {
                self.uint().map_err(|e| format!("Integer {name:?}: {e}"))?;
                &start[..start.len() - self.0.len()]
            }
            _ => {
                let width = match kind {
                    10 => 4,
                    11 | 18 | 19 => 8,
                    14..=16 => 20,
                    17 => 16,
                    20 => 12,
                    _ => return Err(format!("Invalid compact binary type {tag:#x}")),
                };
                self.take(width)
                    .map_err(|e| format!("Fixed field {name:?}: {e}"))?
            }
        };
        let value = FCbFieldView { name, kind, bytes };
        match kind {
            2..=5 => value
                .children(depth, |_| {})
                .map_err(|e| format!("Container {name:?}: {e}"))?,
            7 => {
                std::str::from_utf8(bytes).map_err(|e| format!("String {name:?}: {e}"))?;
            }
            30 => {
                Cursor(bytes)
                    .uint()
                    .map_err(|e| format!("Custom type ID: {e}"))?;
            }
            31 => {
                Cursor(bytes)
                    .string()
                    .map_err(|e| format!("Custom type name: {e}"))?;
            }
            _ => {}
        }
        Ok(value)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FCbFieldView<'a> {
    pub name: Option<&'a str>,
    kind: u8,
    bytes: &'a [u8],
}

impl<'a> FCbFieldView<'a> {
    /// Validate one complete field, including all nested container boundaries.
    pub fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let mut cursor = Cursor(bytes);
        let value = cursor
            .field(None, 0)
            .map_err(|e| format!("Compact binary root: {e}"))?;
        if !cursor.0.is_empty() {
            return Err(format!("{} trailing compact binary bytes", cursor.0.len()));
        }
        Ok(value)
    }

    /// Visit array elements or named object fields in serialization order.
    fn children(self, depth: usize, mut visit: impl FnMut(Self)) -> Result<(), String> {
        let mut body = Cursor(self.bytes);
        let object = matches!(self.kind, 2 | 3);
        let count = if object {
            None
        } else {
            Some(body.uint().map_err(|e| format!("Array count: {e}"))?)
        };
        let shared = if self.kind == 5 || (self.kind == 3 && !body.0.is_empty()) {
            Some(
                body.byte()
                    .map_err(|e| format!("Uniform field type: {e}"))?,
            )
        } else {
            None
        };
        if count.is_some_and(|n| n > body.0.len() as u64) || matches!(shared, Some(1 | 12 | 13)) {
            return Err("Invalid uniform payload or array size".into());
        }
        let mut names = BTreeSet::new();
        let mut index = 0_u64;
        while !body.0.is_empty() {
            let entry = body
                .field(shared, depth + 1)
                .map_err(|e| format!("Child {index}: {e}"))?;
            match (object, entry.name) {
                (true, Some(name)) if !name.is_empty() && names.insert(name) => {}
                (false, None) => {}
                _ => {
                    return Err(format!(
                        "Missing, misplaced or duplicate name at child {index}"
                    ));
                }
            }
            visit(entry);
            index += 1;
        }
        if count.is_some_and(|n| n != index) {
            return Err(format!("Array count mismatch, found {index} elements"));
        }
        Ok(())
    }

    /// Resolve a case-sensitive member of a validated object.
    pub fn get(self, key: &str) -> Result<Option<Self>, String> {
        if !matches!(self.kind, 2 | 3) {
            return Err(format!("Cannot look up {key} on a non-object"));
        }
        let mut found = None;
        self.children(0, |entry| {
            if entry.name == Some(key) {
                found = Some(entry)
            }
        })
        .map_err(|e| format!("Find member {key}: {e}"))?;
        Ok(found)
    }

    /// Return a borrowed UTF-8 value only for string fields.
    pub fn as_str(self) -> Option<&'a str> {
        if self.kind == 7 {
            std::str::from_utf8(self.bytes).ok()
        } else {
            None
        }
    }
}
