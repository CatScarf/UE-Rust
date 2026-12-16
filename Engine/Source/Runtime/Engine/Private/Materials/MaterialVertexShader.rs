use super::{FMaterialCompiler, Pin, Scope, Value, uniform};
use uniform::{FExpression, FSourceTexture};

type Vector = [f32; 3];

enum Operation {
    Position,
    Normal,
    Center,
    Radius,
    Time { real: bool, period: f32 },
    Sine(usize),
    Cosine(usize),
    Expression(FExpression),
}

pub struct FMaterialVertexShader {
    code: Vec<Operation>,
    images: Vec<FSourceTexture>,
    result: usize,
    clocks: [bool; 2],
}

pub struct FMaterialVertexParameters {
    pub position: Vector,
    pub normal: Vector,
    pub uv: [f32; 2],
    pub center: Vector,
    pub radius: f32,
}

impl FMaterialCompiler<'_> {
    /// Lower position offsets independently of fragment registers and their texture residency.
    pub(super) fn bind_vertex_shader(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        constant: Option<&[u8]>,
    ) -> Result<(), String> {
        let mut vertex = Self::new(self.instances, self.resolve);
        vertex.custom = self.custom;
        vertex.spatial = true;
        let root = if let Some(bytes) = constant {
            let delta =
                Value::components(bytes).map_err(|e| format!("Constant vertex offset: {e}"))?;
            vertex.push(0, delta)
        } else {
            vertex.emit(scope, pin, 0)
        }
        .map_err(|e| format!("Compile vertex offset: {e}"))?;
        if vertex.program.instructions[root] == [0.; 4] {
            return Ok(());
        }
        vertex.program.color = root;
        let mut images = Vec::new();
        let program = vertex
            .finish(Some(&mut images))
            .map_err(|e| format!("Link vertex inputs: {e}"))?;
        let mut clocks = [false; 2];
        let mut code = Vec::with_capacity(program.instructions.len());
        for (index, &row) in program.instructions.iter().enumerate() {
            code.push(match row[0] {
                1. => Operation::Position,
                2. => Operation::Normal,
                17. => Operation::Center,
                32. => Operation::Radius,
                29. if matches!(row[1], 0. | 1.) && row[2].is_finite() => {
                    let real = row[1] != 0.;
                    clocks[usize::from(real)] = true;
                    Operation::Time {
                        real,
                        period: row[2],
                    }
                }
                30. if (row[1] as usize) < index => Operation::Sine(row[1] as usize),
                31. if (row[1] as usize) < index => Operation::Cosine(row[1] as usize),
                _ => Operation::Expression(
                    FExpression::link(row, index, images.len())
                        .map_err(|e| format!("Vertex operation {} at {index}: {e}", row[0]))?,
                ),
            });
        }
        self.program.vertex_shader = Some(std::sync::Arc::new(FMaterialVertexShader {
            code,
            images,
            result: program.color,
            clocks,
        }));
        Ok(())
    }
}

impl FMaterialVertexShader {
    /// Mask unused clocks so a paused game does not invalidate game-time-only vertex streams.
    pub fn time_key(&self, clock: [f32; 2]) -> Option<[u32; 2]> {
        self.clocks.contains(&true).then(|| {
            std::array::from_fn(|i| {
                if self.clocks[i] {
                    clock[i].to_bits()
                } else {
                    0
                }
            })
        })
    }

    /// Allocate one scratch register file per draw, reused by all triangle corners.
    pub(crate) fn registers(&self) -> Vec<Vector> {
        vec![[0.; 3]; self.code.len()]
    }

    /// Evaluate a world-space displacement without changing the collision mesh.
    pub(crate) fn position(
        &self,
        input: FMaterialVertexParameters,
        values: &mut [Vector],
        clock: [f32; 2],
    ) -> Result<Vector, String> {
        if values.len() != self.code.len() {
            return Err("Invalid vertex register file".into());
        }
        for (i, op) in self.code.iter().enumerate() {
            values[i] = match op {
                Operation::Position => input.position,
                Operation::Normal => input.normal,
                Operation::Center => input.center,
                Operation::Radius => [input.radius; 3],
                Operation::Time { real, period } => {
                    let value = clock[usize::from(*real)];
                    [if *period == 0. {
                        value
                    } else {
                        value % *period
                    }; 3]
                }
                Operation::Sine(source) => values[*source].map(f32::sin),
                Operation::Cosine(source) => values[*source].map(f32::cos),
                Operation::Expression(expression) => {
                    expression.evaluate(values, &self.images, input.uv)
                }
            };
        }
        let result: Vector =
            std::array::from_fn(|axis| input.position[axis] + values[self.result][axis]);
        if !result.iter().all(|x| x.is_finite()) {
            return Err("Non-finite world position offset".into());
        }
        Ok(result)
    }
}
