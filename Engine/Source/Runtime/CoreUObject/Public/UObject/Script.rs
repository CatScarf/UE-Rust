use crate::{UFunction, package::FPackage};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FFieldPath {
    pub owner: i32,
    pub path: Vec<String>,
}

#[derive(Debug)]
pub enum Operand<'a> {
    Bytes(&'a [u8]),
    Name(String),
    Object(i32),
    Property(FFieldPath),
    Target(usize),
    Expr(FExpression<'a>),
}

#[derive(Debug)]
pub struct FExpression<'a> {
    pub token: u8,
    pub offset: usize,
    pub end: usize,
    pub storage: std::ops::Range<usize>,
    pub operands: Vec<Operand<'a>>,
}

impl FExpression<'_> {
    /// Visit nested parameters in their original evaluation order.
    pub fn visit<'s>(&'s self, callback: &mut impl FnMut(&'s Self)) {
        callback(self);
        for op in &self.operands {
            if let Operand::Expr(child) = op {
                child.visit(callback);
            }
        }
    }

    /// Print nested expressions with VM offsets and resolved package references.
    pub fn disassemble(&self, package: &FPackage) -> Result<String, String> {
        let mut out = format!("{:04x}:{:02x}", self.offset, self.token);
        for op in &self.operands {
            let value = match op {
                Operand::Expr(expr) => format!(
                    "({})",
                    expr.disassemble(package)
                        .map_err(|e| format!("Operand at {}: {e}", self.offset))?
                ),
                Operand::Object(i) => format!(
                    "{}#{i}",
                    package.object(*i).map_err(|e| format!("Object {i}: {e}"))?
                ),
                Operand::Property(p) => format!("{}@{}", p.path.join("."), p.owner),
                Operand::Bytes(bytes) => format!("{bytes:02x?}"),
                Operand::Name(name) => name.clone(),
                Operand::Target(offset) => format!("->{offset:04x}"),
            };
            out.push(' ');
            out.push_str(&value);
        }
        Ok(out)
    }

    /// Resolve direct, virtual and delegate calls against the owning package.
    pub fn call<'p>(&'p self, pkg: &'p FPackage) -> Result<Option<&'p str>, String> {
        match (self.token, self.operands.first()) {
            (0x1b | 0x45, Some(Operand::Name(name))) => Ok(Some(name)),
            (0x1c | 0x46 | 0x63 | 0x68, Some(Operand::Object(i))) => pkg
                .object(*i)
                .map(Some)
                .map_err(|e| format!("Call at {}: {e}", self.offset)),
            _ => Ok(None),
        }
    }
}

#[derive(Debug)]
pub struct FScript<'a> {
    pub statements: Vec<FExpression<'a>>,
    pub size: usize,
}

impl<'a> FScript<'a> {
    /// Reconstruct x64 VM offsets from package indices, serialized names and field paths.
    pub fn load(function: &UFunction<'a>, package: &FPackage) -> Result<Self, String> {
        let mut reader = Reader {
            ar: FArchive::new(function.script),
            package,
            pc: 0,
            remaining: 1_000_000,
        };
        let mut statements = Vec::new();
        while reader.ar.position < function.script.len() {
            let expr = reader.expression(0).map_err(|e| {
                format!(
                    "{} at stored offset {}: {e}",
                    function.name, reader.ar.position
                )
            })?;
            if expr.token == 0x53 && reader.ar.position != function.script.len() {
                return Err(format!("Early script end at {}", expr.offset));
            }
            statements.push(expr);
        }
        if reader.pc != function.bytecode_size {
            return Err(format!(
                "{} expanded to {} bytes, expected {}",
                function.name, reader.pc, function.bytecode_size
            ));
        }
        let script = Self {
            statements,
            size: reader.pc,
        };
        script
            .validate()
            .map_err(|e| format!("{} control flow: {e}", function.name))?;
        Ok(script)
    }

    /// Find a statement at an exact VM instruction boundary.
    pub fn statement(&self, pc: usize) -> Option<&FExpression<'a>> {
        self.statements
            .binary_search_by_key(&pc, |s| s.offset)
            .ok()
            .map(|i| &self.statements[i])
    }

    /// Reject jumps into an operand or beyond the current function.
    fn validate(&self) -> Result<(), String> {
        let mut bad = None;
        for statement in &self.statements {
            statement.visit(&mut |expr| {
                if matches!(expr.token, 0x06 | 0x07 | 0x4c)
                    && let Some(Operand::Target(pc)) = expr.operands.first()
                    && self.statement(*pc).is_none()
                {
                    bad = Some((expr.offset, *pc));
                }
            });
        }
        if let Some((from, to)) = bad {
            return Err(format!("Invalid branch {from} -> {to}"));
        }
        Ok(())
    }
}

struct Reader<'a, 'p> {
    ar: FArchive<'a>,
    package: &'p FPackage,
    pc: usize,
    remaining: usize,
}

impl<'a> Reader<'a, '_> {
    /// Transfer an immediate with identical disk and VM widths.
    fn bytes(&mut self, size: usize) -> Result<&'a [u8], String> {
        let data = self
            .ar
            .take(size)
            .map_err(|e| format!("Immediate at {}: {e}", self.pc))?;
        self.pc += size;
        Ok(data)
    }

    /// Read and validate a signed package object index.
    fn index(&mut self) -> Result<i32, String> {
        let index = self
            .ar
            .i32("reference")
            .map_err(|e| format!("Script reference: {e}"))?;
        self.package
            .object(index)
            .map_err(|e| format!("Resolve script object: {e}"))?;
        Ok(index)
    }

    /// Decode an expression with bounded nesting and allocation.
    fn expression(&mut self, depth: usize) -> Result<FExpression<'a>, String> {
        if depth >= 96 || self.remaining == 0 {
            return Err("Script expression limit exceeded".into());
        }
        self.remaining -= 1;
        let offset = self.pc;
        let start = self.ar.position;
        let token = self.bytes(1).map_err(|e| format!("Token: {e}"))?[0];
        let operands = self
            .operands(token, depth + 1)
            .map_err(|e| format!("Token {token:#04x} at VM {offset}: {e}"))?;
        Ok(FExpression {
            token,
            offset,
            end: self.pc,
            storage: start..self.ar.position,
            operands,
        })
    }

    /// Read one operand while retaining typed references rather than synthesizing native pointers.
    fn operand(&mut self, kind: Kind, depth: usize) -> Result<Operand<'a>, String> {
        match kind {
            Kind::Bytes(n) => self
                .bytes(n)
                .map(Operand::Bytes)
                .map_err(|e| format!("Literal: {e}")),
            Kind::Name => {
                let name = self
                    .package
                    .names
                    .resolve(&mut self.ar)
                    .map_err(|e| format!("Script name: {e}"))?;
                self.pc += 12;
                Ok(Operand::Name(name))
            }
            Kind::Object => {
                let i = self.index().map_err(|e| format!("Object operand: {e}"))?;
                self.pc += 8;
                Ok(Operand::Object(i))
            }
            Kind::Property
                if matches!(
                    self.package.summary.property_version(),
                    425 | 498 | 506 | 510
                ) =>
            {
                let index = self.index().map_err(|e| format!("Legacy property: {e}"))?;
                self.pc += 8;
                let (owner, path) = if index == 0 {
                    (0, Vec::new())
                } else {
                    let name = self
                        .package
                        .object(index)
                        .map_err(|e| format!("Property name: {e}"))?;
                    let outer = if index > 0 {
                        self.package.exports[index as usize - 1].outer
                    } else {
                        self.package.imports[index.unsigned_abs() as usize - 1].outer
                    };
                    (outer, vec![name.into()])
                };
                Ok(Operand::Property(FFieldPath { owner, path }))
            }
            Kind::Property => {
                let count = self
                    .ar
                    .count("field path length")
                    .map_err(|e| format!("Property path: {e}"))?;
                if count > 256 {
                    return Err(format!("Excessive field path length {count}"));
                }
                let mut path = Vec::new();
                for i in 0..count {
                    path.push(
                        self.package
                            .names
                            .resolve(&mut self.ar)
                            .map_err(|e| format!("Path component {i}: {e}"))?,
                    );
                }
                let owner = self.index().map_err(|e| format!("Field owner: {e}"))?;
                self.pc += 8;
                Ok(Operand::Property(FFieldPath { owner, path }))
            }
            Kind::Target => {
                let pc = self
                    .ar
                    .count("code offset")
                    .map_err(|e| format!("Branch: {e}"))?;
                self.pc += 4;
                Ok(Operand::Target(pc))
            }
            Kind::Expr => self
                .expression(depth)
                .map(Operand::Expr)
                .map_err(|e| format!("Child expression: {e}")),
        }
    }

    /// Decode prefix expressions and consume the terminating token of variable arity lists.
    fn operands(&mut self, token: u8, depth: usize) -> Result<Vec<Operand<'a>>, String> {
        use Kind::{Bytes as B, Expr as E, Name as N, Object as O, Property as P};
        let t = Kind::Target;
        let mut ops = Vec::new();
        let (prefix, end): (&[Kind], Option<u8>) = match token {
            0x00..=0x02 | 0x33 | 0x48 | 0x6c => (&[P], None),
            0x04 | 0x4e | 0x4f | 0x51 | 0x5d | 0x67 | 0x6d | 0x72 => (&[E], None),
            0x06 | 0x4c => (&[t], None),
            0x07 => (&[t, E], None),
            0x09 => (&[B(3), E], None),
            0x0b
            | 0x15..=0x17
            | 0x25..=0x28
            | 0x2a
            | 0x2d
            | 0x4a
            | 0x4d
            | 0x50
            | 0x53
            | 0x5a
            | 0x5e
            | 0x73 => (&[], None),
            0x0c | 0x1d | 0x1e | 0x5b => (&[B(4)], None),
            0x0f if self.package.summary.property_version() == 425 => (&[E, E], None),
            0x0f => (&[P, E, E], None),
            0x11 => (&[P, B(1)], None),
            0x12 | 0x19 | 0x1a if self.package.summary.property_version() == 425 => {
                for kind in [E, B(4), P, B(1), E] {
                    let value = self
                        .operand(kind, depth)
                        .map_err(|e| format!("Legacy context: {e}"))?;
                    if !matches!(kind, Kind::Bytes(1)) {
                        ops.push(value)
                    }
                }
                return Ok(ops);
            }
            0x12 | 0x19 | 0x1a => (&[E, B(4), P, E], None),
            0x13 | 0x2e | 0x52 | 0x54 | 0x55 => (&[O, E], None),
            0x14 | 0x43 | 0x44 | 0x5c | 0x5f | 0x60 | 0x62 | 0x6b => (&[E, E], None),
            0x18 => (&[B(4), E], None),
            0x1b | 0x45 => (&[N], Some(0x16)),
            0x1c | 0x46 | 0x63 | 0x68 => (&[O], Some(0x16)),
            0x1f | 0x34 => {
                let start = self.ar.position;
                let width = if token == 0x1f { 1 } else { 2 };
                while self
                    .bytes(width)
                    .map_err(|e| format!("String literal: {e}"))?
                    .iter()
                    .any(|&c| c != 0)
                {}
                let len = self.ar.position - start;
                self.ar
                    .seek(start)
                    .map_err(|e| format!("String span: {e}"))?;
                self.pc -= len;
                return self
                    .bytes(len)
                    .map(|v| vec![Operand::Bytes(v)])
                    .map_err(|e| format!("String bytes: {e}"));
            }
            0x20 => (&[O], None),
            0x21 | 0x4b => (&[N], None),
            0x22 | 0x23 if self.package.summary.ue5 < 1004 => (&[B(12)], None),
            0x22 | 0x23 => (&[B(24)], None),
            0x24 | 0x2c => (&[B(1)], None),
            0x29 if self.package.summary.property_version() == 498 => (&[E, E, E], None),
            0x29 => {
                let kind = self.bytes(1).map_err(|e| format!("Text kind: {e}"))?;
                let extra: &[Kind] = match kind[0] {
                    0 => &[],
                    1 => &[E, E, E],
                    2 => &[E, E, E, E],
                    3 | 4 => &[E],
                    5 => &[O, E, E],
                    n => return Err(format!("Unknown text kind {n}")),
                };
                ops.push(Operand::Bytes(kind));
                for &k in extra {
                    ops.push(
                        self.operand(k, depth)
                            .map_err(|e| format!("Text value: {e}"))?,
                    );
                }
                return Ok(ops);
            }
            0x2b if self.package.summary.ue5 < 1004 => (&[B(40)], None),
            0x2b => (&[B(80)], None),
            0x2f => (&[O, B(4)], Some(0x30)),
            0x31 => (&[E], Some(0x32)),
            0x35..=0x37 => (&[B(8)], None),
            0x38 => (&[B(1), E], None),
            0x39 => (&[E, B(4)], Some(0x3a)),
            0x3b => (&[E, B(4)], Some(0x3c)),
            0x3d => (&[P, B(4)], Some(0x3e)),
            0x3f => (&[P, P, B(4)], Some(0x40)),
            0x41 => (&[B(12)], None),
            0x42 | 0x64 => (&[P, E], None),
            0x61 => (&[N, E, E], None),
            0x65 => (&[P, B(4)], Some(0x66)),
            0x69 => {
                let count = self.bytes(2).map_err(|e| format!("Switch size: {e}"))?;
                let cases = u16::from_le_bytes([count[0], count[1]]);
                ops.push(Operand::Bytes(count));
                for k in [t, E]
                    .into_iter()
                    .chain((0..cases).flat_map(|_| [E, t, E]))
                    .chain([E])
                {
                    ops.push(
                        self.operand(k, depth)
                            .map_err(|e| format!("Switch operand: {e}"))?,
                    );
                }
                if !matches!(ops.get(1),Some(Operand::Target(end)) if *end==self.pc) {
                    return Err(format!("Invalid switch end, expected {}", self.pc));
                }
                for arm in ops[3..].as_chunks::<3>().0 {
                    if !matches!(arm,[Operand::Expr(_),Operand::Target(next),Operand::Expr(value)] if *next==value.end)
                    {
                        return Err("Switch target does not follow case value".into());
                    }
                }
                return Ok(ops);
            }
            _ => return Err(format!("Unsupported expression {token:#04x}")),
        };
        for &kind in prefix {
            ops.push(
                self.operand(kind, depth)
                    .map_err(|e| format!("Operand {}: {e}", ops.len()))?,
            );
        }
        if let Some(end) = end {
            loop {
                let next = self
                    .ar
                    .peek()
                    .map_err(|e| format!("Missing terminator {end:#x}: {e}"))?;
                if next == end {
                    self.bytes(1).map_err(|e| format!("List terminator: {e}"))?;
                    break;
                }
                ops.push(
                    self.operand(E, depth)
                        .map_err(|e| format!("List value: {e}"))?,
                );
            }
        }
        Ok(ops)
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Bytes(usize),
    Name,
    Object,
    Property,
    Target,
    Expr,
}
