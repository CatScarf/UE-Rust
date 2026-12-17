use super::{FMaterialCompiler, Pin, Scope, Value, uniform};
use ue_core::transform::FTransform;
use uniform::{FExpression, FSourceTexture};

type Vector = [f32; 3];

enum Operation {
    Position,
    Normal,
    Center,
    Radius,
    VertexColor(usize),
    LocalToWorldVector(usize),
    CameraPosition,
    ViewToWorldVector(usize),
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
    pub color: [f32; 4],
    pub transform: FTransform,
    pub camera_origin: Vector,
    pub view_axes: [Vector; 3],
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
                47. => Operation::CameraPosition,
                35. if (row[1] as usize) < index => Operation::ViewToWorldVector(row[1] as usize),
                51. if (row[1] as usize) <= 4 => Operation::VertexColor(row[1] as usize),
                59. if (row[1] as usize) < index => Operation::LocalToWorldVector(row[1] as usize),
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
    /// Report whether CPU vertex displacement varies across frames with time clocks.
    pub fn is_dynamic(&self) -> bool {
        self.clocks.contains(&true)
    }

    /// Report whether vertex displacement reads camera position or view-space basis axes.
    pub fn view_dependent(&self) -> bool {
        self.code.iter().any(|op| {
            matches!(
                op,
                Operation::CameraPosition | Operation::ViewToWorldVector(_)
            )
        })
    }

    /// Report whether vertex displacement reads mesh texture coordinate channel zero.
    pub fn uses_uv(&self) -> bool {
        self.code
            .iter()
            .any(|op| matches!(op, Operation::Expression(FExpression::TexCoord(_))))
    }

    /// Mask unused clocks so static and GPU-view-dependent sections remain cached on GPU.
    pub fn time_key(&self, clock: [f32; 2]) -> Option<[u32; 2]> {
        self.is_dynamic().then(|| {
            std::array::from_fn(|i| {
                if self.clocks[i] {
                    clock[i].to_bits()
                } else {
                    0
                }
            })
        })
    }

    /// Emit a single vertex displacement operation as HLSL.
    fn hlsl_op(op: &Operation, vec4: &[bool]) -> Result<(bool, String), String> {
        if let Operation::Expression(e) = op
            && let Some(rhs) = e.hlsl_vec4(vec4)
        {
            return Ok((true, rhs));
        }
        let expr = match op {
            Operation::Position => "InPositionHigh.xyz".to_owned(),
            Operation::Normal => "Normal".to_owned(),
            Operation::Center => "ObjectCenter".to_owned(),
            Operation::Radius => "ObjectRadius.xxx".to_owned(),
            Operation::CameraPosition => "CameraPosition".to_owned(),
            Operation::ViewToWorldVector(s) => {
                format!("(r{s}.x*ViewRight+r{s}.y*ViewUp+r{s}.z*ViewForward)")
            }
            Operation::Sine(s) => format!("sin(r{s})"),
            Operation::Cosine(s) => format!("cos(r{s})"),
            Operation::Expression(e) => e.hlsl(vec4)?,
            Operation::VertexColor(_)
            | Operation::LocalToWorldVector(_)
            | Operation::Time { .. } => {
                return Err("Unsupported node in view-dependent GPU vertex shader".into());
            }
        };
        Ok((false, expr))
    }

    /// Emit the SimpleElement-compatible Main vertex entry header and output forwarding.
    fn vertex_shell(separate_color: bool, separate_extra_uv: bool, body: &str) -> String {
        let mut extra_in = String::new();
        let mut extra_out = String::new();
        let mut extra_assign = String::new();
        let mut texcoord = 3usize;
        if separate_color {
            extra_out.push_str(&format!(",out float4 OutColor2:TEXCOORD{texcoord}"));
            extra_assign.push_str("OutColor2=InPositionLow;\n");
            texcoord += 1;
        }
        if separate_extra_uv {
            extra_in.push_str(",in float4 InExtraUV:ATTRIBUTE5");
            extra_out.push_str(&format!(",out float4 OutExtraUV:TEXCOORD{texcoord}"));
            extra_assign.push_str("OutExtraUV=InExtraUV;\n");
        }
        format!(
            "float4x4 Transform[2];\nvoid Main(in float4 InPositionHigh:ATTRIBUTE0,in float4 InPositionLow:ATTRIBUTE1,\n\
            in float2 InTextureCoordinate:ATTRIBUTE2,in float4 InColor:ATTRIBUTE3,in float4 InHitProxyId:ATTRIBUTE4{extra_in},\n\
            out float2 OutTextureCoordinate:TEXCOORD0,out float4 OutColor:TEXCOORD1,\n\
            out float4 OutHitProxyId:TEXCOORD2{extra_out},out float4 OutPosition:SV_POSITION){{\n\
            {body}OutTextureCoordinate=InTextureCoordinate;\nOutColor=InColor;\nOutHitProxyId=InHitProxyId;\n{extra_assign}}}\n"
        )
    }

    /// Generate a static pass-through vertex shader exposing extra per-vertex interpolants.
    pub fn passthrough_hlsl(separate_color: bool, separate_extra_uv: bool) -> String {
        Self::vertex_shell(
            separate_color,
            separate_extra_uv,
            "OutPosition=mul(InPositionHigh,Transform[0]);\n",
        )
    }

    /// Generate the HLSL SimpleElement-compatible vertex shader when displacement depends on the view.
    pub fn hlsl(&self) -> Result<Option<String>, String> {
        self.hlsl_with_interpolants(false, false)
    }

    /// Generate the HLSL SimpleElement-compatible vertex shader with optional extra interpolants.
    pub fn hlsl_with_interpolants(
        &self,
        separate_color: bool,
        separate_extra_uv: bool,
    ) -> Result<Option<String>, String> {
        if !self.view_dependent() || self.is_dynamic() {
            return Ok(None);
        }
        let mut body = String::from(
            "float3 CameraPosition=Transform[1][0].xyz;\nfloat ObjectRadius=Transform[1][0].w;\n\
            float3 ViewRight=Transform[1][1].xyz;\nfloat3 ViewUp=Transform[1][2].xyz;\n\
            float3 ViewForward=Transform[1][3].xyz;\n\
            float3 ObjectCenter=float3(Transform[1][1].w,Transform[1][2].w,Transform[1][3].w);\n\
            float3 NormalRaw=InHitProxyId.xyz*2.0-1.0;\n\
            float3 Normal=dot(NormalRaw,NormalRaw)>0.0?normalize(NormalRaw):float3(0,0,1);\n\
            float2 UV=InTextureCoordinate;\n",
        );
        let mut vec4 = vec![false; self.code.len()];
        for (i, op) in self.code.iter().enumerate() {
            let (is4, rhs) = Self::hlsl_op(op, &vec4)?;
            vec4[i] = is4;
            if is4 {
                body.push_str(&format!("float4 r4_{i}={rhs};\nfloat3 r{i}=r4_{i}.xyz;\n"));
            } else {
                body.push_str(&format!("float3 r{i}={rhs};\n"));
            }
        }
        body.push_str(&format!(
            "float3 Displaced=InPositionHigh.xyz+r{};\nOutPosition=mul(float4(Displaced,1.0),Transform[0]);\n",
            self.result
        ));
        Ok(Some(Self::vertex_shell(
            separate_color,
            separate_extra_uv,
            &body,
        )))
    }

    /// Mask unused clocks and include view basis hashes when displacement depends on camera pose.
    pub fn view_key(
        &self,
        clock: [f32; 2],
        camera_origin: Vector,
        view_axes: [Vector; 3],
    ) -> Option<[u32; 2]> {
        (self.is_dynamic() || self.view_dependent()).then(|| {
            let mut key = std::array::from_fn(|i| {
                if self.clocks[i] {
                    clock[i].to_bits()
                } else {
                    0
                }
            });
            if self.view_dependent() {
                let mut h = 0xcbf29ce484222325u64;
                for v in camera_origin
                    .into_iter()
                    .chain(view_axes.into_iter().flatten())
                {
                    h ^= u64::from(v.to_bits());
                    h = h.wrapping_mul(0x100000001b3);
                }
                key[0] ^= h as u32;
                key[1] ^= (h >> 32) as u32;
            }
            key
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
        let mut w_values = vec![0.0f32; self.code.len()];
        for (i, op) in self.code.iter().enumerate() {
            let mut w = 0.;
            values[i] = match op {
                Operation::Position => input.position,
                Operation::Normal => input.normal,
                Operation::Center => input.center,
                Operation::Radius => [input.radius; 3],
                Operation::VertexColor(ch) => {
                    if *ch == 0 {
                        w = input.color[3];
                        [input.color[0], input.color[1], input.color[2]]
                    } else {
                        w = input.color[*ch - 1];
                        [w; 3]
                    }
                }
                Operation::CameraPosition => input.camera_origin,
                Operation::ViewToWorldVector(source) => {
                    let v = values[*source];
                    let [right, up, forward] = input.view_axes;
                    std::array::from_fn(|axis| {
                        v[0] * right[axis] + v[1] * up[axis] + v[2] * forward[axis]
                    })
                }
                Operation::LocalToWorldVector(source) => {
                    let v = values[*source];
                    let t = input.transform;
                    let scaled = std::array::from_fn(|axis| t.scale[axis] * f64::from(v[axis]));
                    t.rotation.rotate(scaled).map(|c| c as f32)
                }
                Operation::Time { real, period } => {
                    let value = clock[usize::from(*real)];
                    [if *period == 0. {
                        value
                    } else {
                        value % *period
                    }; 3]
                }
                Operation::Sine(source) => {
                    w = w_values[*source].sin();
                    values[*source].map(f32::sin)
                }
                Operation::Cosine(source) => {
                    w = w_values[*source].cos();
                    values[*source].map(f32::cos)
                }
                Operation::Expression(expression) => {
                    let [x, y, z, alpha] =
                        expression.evaluate_w(&values[..i], &w_values[..i], &self.images, input.uv);
                    w = alpha;
                    [x, y, z]
                }
            };
            w_values[i] = w;
        }
        let result: Vector =
            std::array::from_fn(|axis| input.position[axis] + values[self.result][axis]);
        if !result.iter().all(|x| x.is_finite()) {
            return Err("Non-finite world position offset".into());
        }
        Ok(result)
    }
}
