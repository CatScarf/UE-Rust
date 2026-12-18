use super::{FMaterialCompiler, Pin, Scope, Value, uniform};
use ue_core::transform::FTransform;
use uniform::{FExpression, FSourceTexture};

type Vector = [f32; 3];

enum Operation {
    Position,
    Normal,
    Center,
    Radius,
    LocalBoundsMin,
    LocalBoundsMax,
    VertexColor(usize),
    WorldToTangentVector(usize),
    LocalToWorldVector(usize),
    TransformPosition { source: usize, src: u8, dst: u8 },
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
    pub tangent: [f32; 4],
    pub uvs: [[f32; 2]; 8],
    pub color: [f32; 4],
    pub transform: FTransform,
    pub camera_origin: Vector,
    pub view_axes: [Vector; 3],
    pub center: Vector,
    pub radius: f32,
    pub local_bounds: [Vector; 2],
}

impl FMaterialCompiler<'_> {
    /// Decode one spatial vertex-stage program into an evaluated vertex shader.
    fn compile_vertex_program(
        &self,
        scope: &Scope<'_>,
        pin: Pin,
        constant: Option<&[u8]>,
        uv2_constant: bool,
        skip_zero: bool,
        label: &str,
    ) -> Result<Option<FMaterialVertexShader>, String> {
        let mut vertex = Self::new(self.instances, self.resolve);
        vertex.custom = self.custom;
        vertex.spatial = true;
        let root = if let Some(bytes) = constant {
            let delta = if uv2_constant {
                let [u, v] =
                    Value::components::<2>(bytes).map_err(|e| format!("Constant {label}: {e}"))?;
                [u, v, 0.]
            } else {
                Value::components(bytes).map_err(|e| format!("Constant {label}: {e}"))?
            };
            vertex.push(0, delta)
        } else {
            vertex.emit(scope, pin, 0)
        }
        .map_err(|e| format!("Compile {label}: {e}"))?;
        if skip_zero && vertex.program.instructions[root] == [0.; 4] {
            return Ok(None);
        }
        vertex.program.color = root;
        let mut images = Vec::new();
        let program = vertex
            .finish(Some(&mut images))
            .map_err(|e| format!("Link vertex inputs: {e}"))?;
        let mut clocks = [false; 2];
        let mut code = Vec::with_capacity(program.instructions.len());
        for (index, &row) in program.instructions.iter().enumerate() {
            code.push(Self::decode_vertex_op(
                row,
                index,
                images.len(),
                &mut clocks,
            )?);
        }
        Ok(Some(FMaterialVertexShader {
            code,
            images,
            result: program.color,
            clocks,
        }))
    }

    /// Translate one vertex instruction row into a vertex operation.
    fn decode_vertex_op(
        row: [f32; 4],
        index: usize,
        images: usize,
        clocks: &mut [bool; 2],
    ) -> Result<Operation, String> {
        Ok(match row[0] {
            1. => Operation::Position,
            2. => Operation::Normal,
            17. => Operation::Center,
            53. => Operation::Radius,
            85. => Operation::LocalBoundsMin,
            86. => Operation::LocalBoundsMax,
            47. => Operation::CameraPosition,
            35. if (row[1] as usize) < index => Operation::ViewToWorldVector(row[1] as usize),
            48. if (row[1] as usize) < index => Operation::WorldToTangentVector(row[1] as usize),
            51. if (row[1] as usize) <= 4 => Operation::VertexColor(row[1] as usize),
            59. if (row[1] as usize) < index => Operation::LocalToWorldVector(row[1] as usize),
            69. if (row[1] as usize) < index
                && matches!(row[2], 0. | 1. | 2.)
                && matches!(row[3], 0. | 1. | 2.) =>
            {
                Operation::TransformPosition {
                    source: row[1] as usize,
                    src: row[2] as u8,
                    dst: row[3] as u8,
                }
            }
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
                FExpression::link(row, index, images)
                    .map_err(|e| format!("Vertex operation {} at {index}: {e}", row[0]))?,
            ),
        })
    }

    /// Lower position offsets independently of fragment registers and their texture residency.
    pub(super) fn bind_vertex_shader(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        constant: Option<&[u8]>,
    ) -> Result<(), String> {
        if let Some(shader) =
            self.compile_vertex_program(scope, pin, constant, false, true, "vertex offset")?
        {
            self.program.vertex_shader = Some(std::sync::Arc::new(shader));
        }
        Ok(())
    }

    /// Lower one CustomizedUVs vertex output channel for interpolant evaluation.
    pub(super) fn bind_customized_uv(
        &mut self,
        scope: &Scope<'_>,
        channel: u8,
        pin: Pin,
        constant: Option<&[u8]>,
    ) -> Result<(), String> {
        if channel >= 8 {
            return Err(format!("CustomizedUVs channel {channel} out of range"));
        }
        if let Some(shader) =
            self.compile_vertex_program(scope, pin, constant, true, false, "customized UV")?
        {
            let shader = std::sync::Arc::new(shader);
            if let Some(slot) = self
                .program
                .customized_uvs
                .iter_mut()
                .find(|(ch, _)| *ch == channel)
            {
                slot.1 = shader;
            } else {
                self.program.customized_uvs.push((channel, shader));
            }
        }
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
                Operation::CameraPosition
                    | Operation::ViewToWorldVector(_)
                    | Operation::TransformPosition { src: 2, .. }
                    | Operation::TransformPosition { dst: 2, .. }
            )
        })
    }

    /// Report whether this operation can run inside the view-dependent GPU vertex shader.
    fn supports_gpu(op: &Operation) -> bool {
        match op {
            Operation::Expression(FExpression::TexCoord(_, ch)) => *ch == 0,
            Operation::Expression(FExpression::Sample { .. })
            | Operation::VertexColor(_)
            | Operation::WorldToTangentVector(_)
            | Operation::LocalToWorldVector(_)
            | Operation::TransformPosition { .. }
            | Operation::Time { .. } => false,
            _ => true,
        }
    }

    /// Report whether this shader lowers onto the GPU vertex stage rather than CPU evaluation.
    pub fn uses_gpu_vertex_shader(&self) -> bool {
        self.view_dependent() && !self.is_dynamic() && self.code.iter().all(Self::supports_gpu)
    }

    /// Report whether this shader must evaluate on the CPU per frame or per camera view.
    pub fn uses_cpu_dynamic_evaluation(&self) -> bool {
        self.is_dynamic() || (self.view_dependent() && !self.uses_gpu_vertex_shader())
    }

    /// Report whether vertex displacement reads mesh texture coordinate channel zero.
    pub fn uses_uv(&self) -> bool {
        self.code
            .iter()
            .any(|op| matches!(op, Operation::Expression(FExpression::TexCoord(..))))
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
            Operation::LocalBoundsMin => "(-ObjectRadius.xxx)".to_owned(),
            Operation::LocalBoundsMax => "ObjectRadius.xxx".to_owned(),
            Operation::CameraPosition => "CameraPosition".to_owned(),
            Operation::ViewToWorldVector(s) => {
                format!("(r{s}.x*ViewRight+r{s}.y*ViewUp+r{s}.z*ViewForward)")
            }
            Operation::Sine(s) => format!("sin(r{s})"),
            Operation::Cosine(s) => format!("cos(r{s})"),
            Operation::Expression(e) => e.hlsl(vec4)?,
            Operation::VertexColor(_)
            | Operation::WorldToTangentVector(_)
            | Operation::LocalToWorldVector(_)
            | Operation::TransformPosition { .. }
            | Operation::Time { .. } => {
                return Err("Unsupported node in view-dependent GPU vertex shader".into());
            }
        };
        Ok((false, expr))
    }

    /// Emit the SimpleElement-compatible Main vertex entry header and output forwarding.
    fn vertex_shell_regs(
        separate_color: bool,
        separate_extra_uv: bool,
        extra_uv_regs: u8,
        body: &str,
    ) -> String {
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
            texcoord += 1;
        }
        for reg in 1..=extra_uv_regs {
            let attr = 5 + usize::from(reg);
            extra_in.push_str(&format!(",in float4 InExtraUV{reg}:ATTRIBUTE{attr}"));
            extra_out.push_str(&format!(",out float4 OutExtraUV{reg}:TEXCOORD{texcoord}"));
            extra_assign.push_str(&format!("OutExtraUV{reg}=InExtraUV{reg};\n"));
            texcoord += 1;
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
        Self::passthrough_hlsl_regs(separate_color, separate_extra_uv, 0)
    }

    /// Generate a static pass-through vertex shader exposing optional extended UV registers.
    pub fn passthrough_hlsl_regs(
        separate_color: bool,
        separate_extra_uv: bool,
        extra_uv_regs: u8,
    ) -> String {
        Self::vertex_shell_regs(
            separate_color,
            separate_extra_uv,
            extra_uv_regs,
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
        self.hlsl_with_interpolant_regs(separate_color, separate_extra_uv, 0)
    }

    /// Generate the HLSL SimpleElement-compatible vertex shader with extended UV registers.
    pub fn hlsl_with_interpolant_regs(
        &self,
        separate_color: bool,
        separate_extra_uv: bool,
        extra_uv_regs: u8,
    ) -> Result<Option<String>, String> {
        if !self.uses_gpu_vertex_shader() {
            return Ok(None);
        }
        let rotate_helper = if self
            .code
            .iter()
            .any(|op| matches!(op, Operation::Expression(FExpression::RotateAboutAxis(..))))
        {
            "float3 RotateAboutAxis(float4 NormalizedRotationAxisAndAngle,float3 PositionOnAxis,float3 Position){\n\
            float3 ClosestPointOnAxis=PositionOnAxis+NormalizedRotationAxisAndAngle.xyz*dot(NormalizedRotationAxisAndAngle.xyz,Position-PositionOnAxis);\n\
            float3 UAxis=Position-ClosestPointOnAxis;\n\
            float3 VAxis=cross(NormalizedRotationAxisAndAngle.xyz,UAxis);\n\
            float CosAngle,SinAngle;\nsincos(NormalizedRotationAxisAndAngle.w,SinAngle,CosAngle);\n\
            return (ClosestPointOnAxis+UAxis*CosAngle+VAxis*SinAngle)-Position;\n}\n"
        } else {
            ""
        };
        let mut body = format!(
            "{rotate_helper}float3 CameraPosition=Transform[1][0].xyz;\nfloat ObjectRadius=Transform[1][0].w;\n\
            float3 ViewRight=Transform[1][1].xyz;\nfloat3 ViewUp=Transform[1][2].xyz;\n\
            float3 ViewForward=Transform[1][3].xyz;\n\
            float3 ObjectCenter=float3(Transform[1][1].w,Transform[1][2].w,Transform[1][3].w);\n\
            float3 NormalRaw=InHitProxyId.xyz*2.0-1.0;\n\
            float3 Normal=dot(NormalRaw,NormalRaw)>0.0?normalize(NormalRaw):float3(0,0,1);\n\
            float2 UV=InTextureCoordinate;\n"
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
        Ok(Some(Self::vertex_shell_regs(
            separate_color,
            separate_extra_uv,
            extra_uv_regs,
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
    pub fn registers(&self) -> Vec<Vector> {
        vec![[0.; 3]; self.code.len()]
    }

    /// Evaluate a world-space displacement without changing the collision mesh.
    pub fn position(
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
                Operation::LocalBoundsMin => input.local_bounds[0],
                Operation::LocalBoundsMax => input.local_bounds[1],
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
                Operation::WorldToTangentVector(source) => {
                    let v = values[*source];
                    let [tx, ty, tz, sign] = input.tangent;
                    let [nx, ny, nz] = input.normal;
                    let (t, b, n) = if sign != 0. && tx.hypot(ty).hypot(tz) > 1e-6 {
                        let b = [
                            (ny * tz - nz * ty) * sign,
                            (nz * tx - nx * tz) * sign,
                            (nx * ty - ny * tx) * sign,
                        ];
                        ([tx, ty, tz], b, [nx, ny, nz])
                    } else {
                        let up = if nz.abs() < 0.999 {
                            [0., 0., 1.]
                        } else {
                            [1., 0., 0.]
                        };
                        let raw = [
                            ny * up[2] - nz * up[1],
                            nz * up[0] - nx * up[2],
                            nx * up[1] - ny * up[0],
                        ];
                        let len = raw[0].hypot(raw[1]).hypot(raw[2]).max(1e-6);
                        let t = raw.map(|c| c / len);
                        let b = [
                            ny * t[2] - nz * t[1],
                            nz * t[0] - nx * t[2],
                            nx * t[1] - ny * t[0],
                        ];
                        (t, b, [nx, ny, nz])
                    };
                    [
                        t[0] * v[0] + t[1] * v[1] + t[2] * v[2],
                        b[0] * v[0] + b[1] * v[1] + b[2] * v[2],
                        n[0] * v[0] + n[1] * v[1] + n[2] * v[2],
                    ]
                }
                Operation::LocalToWorldVector(source) => {
                    let v = values[*source];
                    let t = input.transform;
                    let scaled = std::array::from_fn(|axis| t.scale[axis] * f64::from(v[axis]));
                    t.rotation.rotate(scaled).map(|c| c as f32)
                }
                Operation::TransformPosition { source, src, dst } => {
                    let v = values[*source];
                    let v64 = [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])];
                    let world = match src {
                        0 => input.transform.position(v64),
                        1 => v64,
                        _ => std::array::from_fn(|axis| {
                            v64[axis] + f64::from(input.camera_origin[axis])
                        }),
                    };
                    let out = match dst {
                        0 => input.transform.inverse_position(world),
                        1 => world,
                        _ => std::array::from_fn(|axis| {
                            world[axis] - f64::from(input.camera_origin[axis])
                        }),
                    };
                    out.map(|c| c as f32)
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
                Operation::Expression(FExpression::TexCoord([u, v], ch)) => {
                    let coord = input.uvs[usize::from(*ch)];
                    [coord[0] * u, coord[1] * v, 0.]
                }
                Operation::Expression(expression) => {
                    let [x, y, z, alpha] = expression.evaluate_w(
                        &values[..i],
                        &w_values[..i],
                        &self.images,
                        input.uvs[0],
                    );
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
