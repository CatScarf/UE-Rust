use super::{FMaterialProgram, UTexture2D};

type Color = [f32; 3];

pub(super) struct FSourceTexture {
    pub(super) cube: bool,
    generate_mips: bool,
    package: String,
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
    linear: [f32; 256],
}

impl FSourceTexture {
    /// Return the native sampling resolution for an immutable brush.
    pub(super) fn extent(&self) -> [usize; 2] {
        [self.width, self.height]
    }

    /// Preserve the six face slices until each has independently generated its mip chain.
    pub(super) fn read_image(
        package: &str,
        bytes: &[u8],
        allow_cube: bool,
    ) -> Result<Self, String> {
        let data = UTexture2D::build_source(bytes, allow_cube)
            .map_err(|e| format!("Source texture: {e}"))?;
        let (source, srgb, cube) = (data.image, data.srgb, data.cube);
        let (width, height) = (source.width, source.height);
        let pixels = if cube {
            use ue_core::thumbnail::EThumbnailPayload;
            match source.encoding {
                EThumbnailPayload::Bgra8 => source.compressed.as_chunks::<4>().0.to_vec(),
                EThumbnailPayload::Gray8 => source
                    .compressed
                    .into_iter()
                    .map(|x| [x, x, x, 255])
                    .collect(),
                _ => return Err("Encoded cube payload".into()),
            }
        } else {
            image_wrapper::FImage::decode(&source)
                .map_err(|e| format!("Decode source: {e}"))?
                .pixels
        };
        if width == 0 || height == 0 || width.checked_mul(height) != Some(pixels.len()) {
            return Err(format!("Invalid source {width}x{height}"));
        }
        let linear = std::array::from_fn(|i| {
            let v = i as f32 / 255.;
            if !srgb {
                v
            } else if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        Ok(Self {
            cube,
            generate_mips: data.generate_mips,
            package: package.to_owned(),
            width,
            height,
            pixels,
            linear,
        })
    }

    /// Preserve native source resolution while converting color to linear UNORM for particle SRVs.
    pub(super) fn sprite_texture(self) -> Result<super::FMaterialTexture, String> {
        let mut mips = Vec::new();
        let mut pixels = self.pixels;
        for texel in &mut pixels {
            for channel in &mut texel[..3] {
                *channel = (self.linear[*channel as usize] * 255.).round() as u8;
            }
        }
        let height = if self.cube { self.width } else { self.height };
        for face in pixels.chunks_exact(self.width * height) {
            let mut emit = |_: usize, _: usize, level: &[[u8; 4]]| {
                let mut bytes = Vec::with_capacity(level.len() * 4);
                for &[b, g, r, a] in level {
                    bytes.extend_from_slice(&[r, g, b, a]);
                }
                mips.push(bytes);
            };
            if self.generate_mips {
                texture_compressor::FTextureCompressorModule::generate_mip_chain(
                    self.width, height, face, false, emit,
                )
                .map_err(|e| format!("Particle texture {}: {e}", self.package))?;
            } else {
                emit(self.width, height, face);
            }
        }
        Ok(super::FMaterialTexture {
            extent: [self.width as u32, height as u32],
            srgb: false,
            mips,
        })
    }

    /// Decode a source texel to linear RGB without applying gamma to opacity.
    fn texel(&self, x: usize, y: usize) -> [f32; 4] {
        let [b, g, r, a] = self.pixels[y * self.width + x];
        [
            self.linear[r as usize],
            self.linear[g as usize],
            self.linear[b as usize],
            f32::from(a) / 255.,
        ]
    }

    /// Resolve a wrapped texel pair around the sample center, including negative coordinates.
    fn wrap(value: f32, size: usize) -> (usize, usize, f32) {
        let x = value.rem_euclid(1.) * size as f32 - 0.5;
        let i = x.floor();
        let left = (i as isize).rem_euclid(size as isize) as usize;
        (left, (left + 1) % size, x - i)
    }

    /// Sample the original image at LOD zero for a fixed source mesh UV.
    fn sample(&self, [u, v, _]: Color, channel: usize, normal: bool) -> Color {
        let (x0, x1, dx) = Self::wrap(u, self.width);
        let (y0, y1, dy) = Self::wrap(v, self.height);
        let a = self.texel(x0, y0);
        let b = self.texel(x1, y0);
        let c = self.texel(x0, y1);
        let d = self.texel(x1, y1);
        let rgba: [f32; 4] = std::array::from_fn(|i| {
            let top = a[i] + dx * (b[i] - a[i]);
            let bottom = c[i] + dx * (d[i] - c[i]);
            top + dy * (bottom - top)
        });
        Self::select(rgba, channel, normal)
    }

    /// Select the requested material output after optional normal reconstruction.
    fn select(mut rgba: [f32; 4], channel: usize, normal: bool) -> Color {
        if normal {
            let x = 2. * rgba[0] - 1.;
            let y = 2. * rgba[1] - 1.;
            rgba = [x, y, (1. - x * x - y * y).max(0.).sqrt(), 1.];
        }
        if channel == 0 {
            [rgba[0], rgba[1], rgba[2]]
        } else {
            [rgba[channel - 1]; 3]
        }
    }
}

/// Match shader quantization for uniform folding and sampled vertex colors.
pub(super) fn quantize(op: u8, value: Color) -> Color {
    value.map(|v| match op {
        21 => v.ceil(),
        22 => v.floor(),
        23 => v - v.floor(),
        24 => v.round_ties_even(),
        _ => v.trunc(),
    })
}

/// Evaluate a scalar three-channel inner product before replicating it across the output.
pub(super) fn dot(a: Color, b: Color) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[derive(Clone)]
pub(super) enum FExpression {
    Constant(Color),
    TexCoord([f32; 2], u8),
    Mask(usize, [usize; 3]),
    Arithmetic(u8, usize, usize),
    Quantize(u8, usize),
    Absolute(usize),
    Saturate(usize),
    Lerp(usize, usize, usize),
    Dot(usize, usize),
    Normalize(usize),
    Sphere(usize, usize, usize),
    Power(usize, usize),
    Clamp(usize, usize, usize),
    Fmod(usize, usize),
    SelectPositive(usize, usize, usize),
    Min(usize, usize),
    Max(usize, usize),
    Step(usize, usize),
    Cross(usize, usize),
    Distance(usize, usize),
    Sqrt(usize),
    Sign(usize),
    Length(usize),
    AlphaW(usize),
    Pack4(usize, usize, u8),
    RotateAboutAxis(usize, usize, usize),
    Sample {
        texture: usize,
        uv: usize,
        output: usize,
        normal: bool,
    },
}

impl FExpression {
    /// Reject varying view inputs before creating a cache shared by every animation frame.
    pub(super) fn link(
        [op, x, y, z]: [f32; 4],
        cursor: usize,
        images: usize,
    ) -> Result<Self, String> {
        let a = x as usize;
        let b = y as usize;
        let c = z as usize;
        let index = op as u8;
        if ![op, x, y, z].iter().all(|v| v.is_finite()) || f32::from(index) != op {
            return Err(format!("Invalid expression at {cursor}"));
        }
        let value = match index {
            0 => Self::Constant([x, y, z]),
            3 if a < cursor && b < 3 && c < 3 => Self::Mask(a, [b, c, b]),
            4..=7 if a < cursor && b < cursor => Self::Arithmetic(index, a, b),
            21..=25 if a < cursor => Self::Quantize(index, a),
            8 if a < cursor => Self::Absolute(a),
            9 if a < cursor => Self::Saturate(a),
            28 if a < cursor && b < cursor => Self::Dot(a, b),
            32 if a < cursor => Self::Normalize(a),
            34 if a < cursor && b < cursor && c < cursor => Self::Sphere(a, b, c),
            33 if a < cursor && b < cursor => Self::Power(a, b),
            27 if a < cursor && b < cursor && c < cursor => Self::Clamp(a, b, c),
            10 if a < cursor && b < cursor && c < cursor => Self::Lerp(a, b, c),
            54 if a < cursor && b < cursor => Self::Fmod(a, b),
            55 if a < cursor && b < cursor && c < cursor => Self::SelectPositive(a, b, c),
            56 if a < cursor && b < cursor => Self::Min(a, b),
            57 if a < cursor && b < cursor => Self::Max(a, b),
            87 if a < cursor && b < cursor => Self::Step(a, b),
            58 if a < cursor && b < cursor => Self::Cross(a, b),
            45 if a < cursor && b < cursor => Self::Distance(a, b),
            50 if a < cursor => Self::Sqrt(a),
            61 if a < cursor => Self::Sign(a),
            62 if a < cursor => Self::Length(a),
            70 if a < cursor => Self::AlphaW(a),
            71 if a < cursor && b < cursor && c <= 2 => Self::Pack4(a, b, c as u8),
            80 if a < cursor && b < cursor && c < cursor => Self::RotateAboutAxis(a, b, c),
            11 | 14 if a < cursor && b <= 4 && c < images => Self::Sample {
                texture: c,
                uv: a,
                output: b,
                normal: index == 14,
            },
            12 if c < 8 => Self::TexCoord([x, y], c as u8),
            1 | 2 | 13 => return Err(format!("Expression {cursor} varies with the view or pose")),
            _ => return Err(format!("Invalid register reference in expression {cursor}")),
        };
        Ok(value)
    }

    /// Evaluate a scalar arithmetic operator on one lane with safe division clamping.
    fn eval_arith(op: u8, x: f32, y: f32) -> f32 {
        match op {
            4 => x + y,
            5 => x - y,
            6 => x * y,
            _ => x / if y < 0. { y.min(-1e-8) } else { y.max(1e-8) },
        }
    }

    /// Evaluate one validated row in dependency order while retaining a fourth vector channel.
    /// Return the offset to `pos` when rotating around `axis` through `pivot` by `angle` radians.
    fn eval_rotate_about_axis(axis: Color, angle: f32, pivot: Color, pos: Color) -> Color {
        let rel = [pos[0] - pivot[0], pos[1] - pivot[1], pos[2] - pivot[2]];
        let along = dot(axis, rel);
        let closest = [
            pivot[0] + axis[0] * along,
            pivot[1] + axis[1] * along,
            pivot[2] + axis[2] * along,
        ];
        let u = [
            pos[0] - closest[0],
            pos[1] - closest[1],
            pos[2] - closest[2],
        ];
        let v = [
            axis[1] * u[2] - axis[2] * u[1],
            axis[2] * u[0] - axis[0] * u[2],
            axis[0] * u[1] - axis[1] * u[0],
        ];
        let (s, c) = angle.sin_cos();
        [
            closest[0] + u[0] * c + v[0] * s - pos[0],
            closest[1] + u[1] * c + v[1] * s - pos[1],
            closest[2] + u[2] * c + v[2] * s - pos[2],
        ]
    }

    /// Evaluate the scalar W channel for a single uniform expression register.
    pub(super) fn evaluate_w(
        &self,
        r: &[Color],
        w: &[f32],
        images: &[FSourceTexture],
        uv: [f32; 2],
    ) -> [f32; 4] {
        if let Self::RotateAboutAxis(a, b, c) = *self {
            let [x, y, z] = Self::eval_rotate_about_axis(r[a], w[a], r[b], r[c]);
            return [x, y, z, 0.];
        }
        let [x, y, z] = self.evaluate(r, images, uv);
        let alpha = match *self {
            Self::AlphaW(a) => return [w[a]; 4],
            Self::Pack4(a, b, mode) => {
                return match mode {
                    0 => [r[a][0], r[a][1], r[a][2], r[b][0]],
                    1 => [r[a][0], r[a][1], r[b][0], r[b][1]],
                    _ => [r[a][0], r[b][0], r[b][1], r[b][2]],
                };
            }
            Self::Arithmetic(op, a, b) => Self::eval_arith(op, w[a], w[b]),
            Self::Absolute(a) => w[a].abs(),
            Self::Saturate(a) => w[a].clamp(0., 1.),
            Self::Power(a, b) => w[a].max(0.).powf(w[b]),
            Self::Clamp(a, b, t) => w[a].max(w[b]).min(w[t]),
            Self::Lerp(a, b, t) => w[a] + w[t] * (w[b] - w[a]),
            Self::Fmod(a, b) => w[a] % w[b],
            Self::Min(a, b) => w[a].min(w[b]),
            Self::Max(a, b) => w[a].max(w[b]),
            Self::Step(y, x) => {
                if w[x] >= w[y] {
                    1.
                } else {
                    0.
                }
            }
            Self::Quantize(op, a) => quantize(op, [w[a]; 3])[0],
            Self::Sqrt(a) => w[a].max(0.).sqrt(),
            Self::SelectPositive(c, a, b) => {
                if r[c][0] > 0. {
                    w[a]
                } else {
                    w[b]
                }
            }
            Self::Sign(a) => {
                if w[a] > 0. {
                    1.
                } else if w[a] < 0. {
                    -1.
                } else {
                    0.
                }
            }
            Self::Sample {
                texture,
                uv: reg,
                normal,
                ..
            } => images[texture].sample(r[reg], 4, normal)[0],
            _ => 0.,
        };
        [x, y, z, alpha]
    }

    /// Evaluate one validated row in dependency order.
    pub(super) fn evaluate(&self, r: &[Color], images: &[FSourceTexture], uv: [f32; 2]) -> Color {
        match *self {
            Self::Constant(value) => value,
            Self::TexCoord([u, v], ch) => {
                if ch == 0 {
                    [uv[0] * u, uv[1] * v, 0.]
                } else {
                    [0.; 3]
                }
            }
            Self::Mask(a, mask) => mask.map(|i| r[a][i]),
            Self::Arithmetic(op, a, b) => std::array::from_fn(|i| {
                let x = r[a][i];
                let y = r[b][i];
                match op {
                    4 => x + y,
                    5 => x - y,
                    6 => x * y,
                    _ => x / if y < 0. { y.min(-1e-8) } else { y.max(1e-8) },
                }
            }),
            Self::Quantize(op, a) => quantize(op, r[a]),
            Self::Absolute(a) => r[a].map(f32::abs),
            Self::Saturate(a) => r[a].map(|x| x.clamp(0., 1.)),
            Self::Dot(a, b) => [dot(r[a], r[b]); 3],
            Self::Normalize(a) => {
                let length = dot(r[a], r[a]).sqrt().max(f32::MIN_POSITIVE);
                r[a].map(|v| v / length)
            }
            Self::Sphere(offset, radius, hardness) => {
                let [x, y, _] = r[offset];
                let distance = (x * x + y * y).sqrt() / r[radius][0].max(1e-5);
                let softness = (1. - r[hardness][0]).max(1e-5);
                [((1. - distance) / softness).clamp(0., 1.); 3]
            }
            Self::Power(a, b) => std::array::from_fn(|i| r[a][i].max(0.).powf(r[b][i])),
            Self::Clamp(a, b, t) => std::array::from_fn(|i| r[a][i].max(r[b][i]).min(r[t][i])),
            Self::Lerp(a, b, t) => std::array::from_fn(|i| r[a][i] + r[t][i] * (r[b][i] - r[a][i])),
            Self::Fmod(a, b) => std::array::from_fn(|i| r[a][i] % r[b][i]),
            Self::SelectPositive(c, a, b) => {
                if r[c][0] > 0. {
                    r[a]
                } else {
                    r[b]
                }
            }
            Self::Min(a, b) => std::array::from_fn(|i| r[a][i].min(r[b][i])),
            Self::Max(a, b) => std::array::from_fn(|i| r[a][i].max(r[b][i])),
            Self::Step(y, x) => std::array::from_fn(|i| if r[x][i] >= r[y][i] { 1. } else { 0. }),
            Self::Distance(a, b) => {
                [(r[a][0] - r[b][0])
                    .hypot(r[a][1] - r[b][1])
                    .hypot(r[a][2] - r[b][2]); 3]
            }
            Self::Sqrt(a) => r[a].map(|x| x.max(0.).sqrt()),
            Self::Sign(a) => r[a].map(|x| {
                if x > 0. {
                    1.
                } else if x < 0. {
                    -1.
                } else {
                    0.
                }
            }),
            Self::Length(a) => [r[a][0].hypot(r[a][1]).hypot(r[a][2]); 3],
            Self::Cross(a, b) => {
                let (u, v) = (r[a], r[b]);
                [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ]
            }
            Self::AlphaW(_) => [0.; 3],
            Self::Pack4(a, b, mode) => match mode {
                0 => r[a],
                1 => [r[a][0], r[a][1], r[b][0]],
                _ => [r[a][0], r[b][0], r[b][1]],
            },
            Self::RotateAboutAxis(a, b, c) => Self::eval_rotate_about_axis(r[a], 0., r[b], r[c]),
            Self::Sample {
                texture,
                uv,
                output,
                normal,
            } => images[texture].sample(r[uv], output, normal),
        }
    }

    /// Promote element-wise vertex ops to float4 when either operand carries a fourth channel.
    pub(super) fn hlsl_vec4(&self, vec4: &[bool]) -> Option<String> {
        let is4 = |i: usize| vec4.get(i).copied().unwrap_or(false);
        let arg = |i: usize| {
            if is4(i) {
                format!("r4_{i}")
            } else {
                format!("float4(r{i},0)")
            }
        };
        match *self {
            Self::Pack4(a, b, 0) => Some(format!("float4(r{a},r{b}.x)")),
            Self::Pack4(a, b, 1) => Some(format!("float4(r{a}.xy,r{b}.xy)")),
            Self::Pack4(a, b, _) => Some(format!("float4(r{a}.x,r{b})")),
            Self::Arithmetic(op, a, b) if is4(a) || is4(b) => {
                let (x, y) = (arg(a), arg(b));
                Some(match op {
                    4 => format!("{x}+{y}"),
                    5 => format!("{x}-{y}"),
                    6 => format!("{x}*{y}"),
                    _ => format!("{x}/(max(abs({y}),1e-8)*(2*step(0,{y})-1))"),
                })
            }
            Self::Quantize(op, a) if is4(a) => {
                let f = ["ceil", "floor", "frac", "round", "trunc"][usize::from(op - 21)];
                Some(format!("{f}(r4_{a})"))
            }
            Self::Absolute(a) if is4(a) => Some(format!("abs(r4_{a})")),
            Self::Saturate(a) if is4(a) => Some(format!("saturate(r4_{a})")),
            Self::Power(a, b) if is4(a) || is4(b) => {
                Some(format!("pow(max({},0.0),{})", arg(a), arg(b)))
            }
            Self::Clamp(a, b, t) if is4(a) || is4(b) || is4(t) => {
                Some(format!("min(max({},{}),{})", arg(a), arg(b), arg(t)))
            }
            Self::Lerp(a, b, t) if is4(a) || is4(b) || is4(t) => {
                Some(format!("lerp({},{},{})", arg(a), arg(b), arg(t)))
            }
            Self::Fmod(a, b) if is4(a) || is4(b) => Some(format!("fmod({},{})", arg(a), arg(b))),
            Self::SelectPositive(c, a, b) if is4(a) || is4(b) => {
                Some(format!("(r{c}.x>0?{}:{})", arg(a), arg(b)))
            }
            Self::Min(a, b) if is4(a) || is4(b) => Some(format!("min({},{})", arg(a), arg(b))),
            Self::Max(a, b) if is4(a) || is4(b) => Some(format!("max({},{})", arg(a), arg(b))),
            Self::Step(y, x) if is4(y) || is4(x) => Some(format!("step({},{})", arg(y), arg(x))),
            Self::Sign(a) if is4(a) => Some(format!("sign(r4_{a})")),
            Self::Sqrt(a) if is4(a) => Some(format!("sqrt(max(r4_{a},0.0))")),
            _ => None,
        }
    }

    /// Lower one pose-independent expression node into HLSL vertex-shader code.
    pub(super) fn hlsl(&self, vec4: &[bool]) -> Result<String, String> {
        Ok(match *self {
            Self::AlphaW(a) => {
                if vec4.get(a).copied().unwrap_or(false) {
                    format!("r4_{a}.www")
                } else {
                    "float3(0,0,0)".to_owned()
                }
            }
            Self::Constant([x, y, z]) => format!("float3({x:?},{y:?},{z:?})"),
            Self::TexCoord([u, v], 0) => format!("float3(UV*float2({u:?},{v:?}),0)"),
            Self::TexCoord(..) => {
                return Err("Extra UV channel in view-dependent vertex shader".into());
            }
            Self::Mask(a, [c0, c1, c2]) => format!("float3(r{a}[{c0}],r{a}[{c1}],r{a}[{c2}])"),
            Self::Arithmetic(4, a, b) => format!("r{a}+r{b}"),
            Self::Arithmetic(5, a, b) => format!("r{a}-r{b}"),
            Self::Arithmetic(6, a, b) => format!("r{a}*r{b}"),
            Self::Arithmetic(_, a, b) => {
                format!("r{a}/(max(abs(r{b}),1e-8)*(2*step(0,r{b})-1))")
            }
            Self::Quantize(op, a) => {
                let name = ["ceil", "floor", "frac", "round", "trunc"][usize::from(op - 21)];
                format!("{name}(r{a})")
            }
            Self::Absolute(a) => format!("abs(r{a})"),
            Self::Saturate(a) => format!("saturate(r{a})"),
            Self::Dot(a, b) => format!("dot(r{a},r{b}).xxx"),
            Self::Normalize(a) => format!("(dot(r{a},r{a})>0?normalize(r{a}):float3(0,0,0))"),
            Self::Sphere(o, r, h) => {
                format!("saturate((1-length(r{o}.xy)/max(r{r}.x,1e-5))/max(1-r{h}.x,1e-5)).xxx")
            }
            Self::Power(a, b) => format!("pow(max(r{a},0.0),r{b})"),
            Self::Clamp(a, b, t) => format!("min(max(r{a},r{b}),r{t})"),
            Self::Lerp(a, b, t) => format!("lerp(r{a},r{b},r{t})"),
            Self::Fmod(a, b) => format!("fmod(r{a},r{b})"),
            Self::SelectPositive(c, a, b) => format!("(r{c}.x>0?r{a}:r{b})"),
            Self::Min(a, b) => format!("min(r{a},r{b})"),
            Self::Max(a, b) => format!("max(r{a},r{b})"),
            Self::Step(y, x) => format!("step(r{y},r{x})"),
            Self::Distance(a, b) => format!("length(r{a}-r{b}).xxx"),
            Self::Sign(a) => format!("sign(r{a})"),
            Self::Length(a) => format!("length(r{a}).xxx"),
            Self::Sqrt(a) => format!("sqrt(max(r{a},0.0))"),
            Self::Cross(a, b) => format!("cross(r{a},r{b})"),
            Self::RotateAboutAxis(a, b, c) => {
                let axis = if vec4.get(a).copied().unwrap_or(false) {
                    format!("r4_{a}")
                } else {
                    format!("float4(r{a},0)")
                };
                format!("RotateAboutAxis({axis},r{b},r{c})")
            }
            Self::Pack4(..) | Self::Sample { .. } => {
                return Err("Texture sample in view-dependent vertex shader".into());
            }
        })
    }
}

pub struct FMaterialVertexColors {
    pub first_person: super::FFirstPersonMaterial,
    code: Vec<FExpression>,
    images: Vec<FSourceTexture>,
    output: usize,
}

impl FMaterialVertexColors {
    /// Lower the material compiler's live register table to a pose-independent evaluator.
    pub(super) fn link(
        program: FMaterialProgram,
        images: Vec<FSourceTexture>,
    ) -> Result<Self, String> {
        if program.color >= program.instructions.len() || program.instructions.len() > 64 {
            return Err("Invalid color register table".into());
        }
        let mut code = Vec::with_capacity(program.instructions.len());
        for row in program.instructions {
            let op = FExpression::link(row, code.len(), images.len())
                .map_err(|e| format!("Color expression: {e}"))?;
            code.push(op)
        }
        Ok(Self {
            code,
            images,
            output: program.color,
            first_person: Default::default(),
        })
    }

    /// Evaluate one unclamped uniform expression without allocating per-texel scratch.
    pub(super) fn texel(&self, uv: [f32; 2], registers: &mut [Color; 64]) -> Color {
        for (i, op) in self.code.iter().enumerate() {
            registers[i] = op.evaluate(&registers[..i], &self.images, uv)
        }
        registers[self.output]
    }

    /// Return the live package bindings in compiler order for material inspection.
    pub fn textures(&self) -> impl Iterator<Item = &str> {
        self.images.iter().map(|image| image.package.as_str())
    }

    /// Bake periodic mesh UV expressions and coverage using a shared texel-center grid.
    pub fn mesh_texture(&self, mask: Option<&Self>) -> Result<super::FMaterialTexture, String> {
        let mut width = 1;
        let mut height = 1;
        for image in self
            .images
            .iter()
            .chain(mask.into_iter().flat_map(|m| m.images.iter()))
        {
            width = width.max(image.width);
            height = height.max(image.height);
        }
        let count = width
            .checked_mul(height)
            .filter(|n| *n <= 1 << 26)
            .ok_or("Mesh texture dimensions overflow")?;
        let mut pixels = Vec::with_capacity(count);
        for y in 0..height {
            let coords = (0..width).map(|x| {
                [
                    (x as f32 + 0.5) / width as f32,
                    (y as f32 + 0.5) / height as f32,
                ]
            });
            let rgb = self
                .sample(coords.clone())
                .map_err(|e| format!("Color row {y}: {e}"))?;
            let coverage = mask
                .map(|m| m.sample(coords))
                .transpose()
                .map_err(|e| format!("Mask row {y}: {e}"))?;
            for (i, [r, g, b]) in rgb.into_iter().enumerate() {
                let a = coverage.as_ref().map_or(1., |row| row[i][0]);
                pixels.push(ue_core::color::FLinearColor([r, g, b, a]).to_bgra());
            }
        }
        Self::compress(width, height, &pixels).map_err(|e| format!("Mesh color mip chain: {e}"))
    }

    /// Resolve aligned, periodic UV inputs into a hardware texture at source resolution.
    pub fn base_color_texture(&self) -> Result<Option<super::FMaterialTexture>, String> {
        let Some(first) = self.images.first() else {
            return Ok(None);
        };
        let width = first.width;
        let height = first.height;
        if self
            .images
            .iter()
            .any(|image| image.width != width || image.height != height)
        {
            return Ok(None);
        }
        for op in &self.code {
            if let FExpression::Sample { uv, .. } = op
                && !matches!(self.code[*uv], FExpression::TexCoord([1., 1.], 0))
            {
                return Ok(None);
            }
        }
        let mut pixels = vec![[0u8; 4]; width * height];
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8)
            .min(height);
        let rows = height.div_ceil(threads);
        std::thread::scope(|scope| {
            let mut jobs = Vec::new();
            for (i, block) in pixels.chunks_mut(rows * width).enumerate() {
                jobs.push(
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || self.fill(block, width, height, i * rows))
                        .map_err(|e| format!("Create texture job: {e}"))?,
                )
            }
            for job in jobs {
                job.join()
                    .map_err(|_| "Material sampling worker panicked")?
                    .map_err(|e| format!("Surface rows: {e}"))?;
            }
            Ok::<_, String>(())
        })
        .map_err(|e| format!("Evaluate color texture: {e}"))?;
        Self::compress(width, height, &pixels)
            .map(Some)
            .map_err(|e| format!("Aligned mips: {e}"))
    }

    /// Generate all RGBA levels from the evaluated BGRA material grid.
    pub(super) fn compress(
        width: usize,
        height: usize,
        pixels: &[[u8; 4]],
    ) -> Result<super::FMaterialTexture, String> {
        let mut mips = Vec::new();
        texture_compressor::FTextureCompressorModule::generate_mip_chain(
            width,
            height,
            pixels,
            true,
            |_, _, level| {
                let mut bytes = Vec::with_capacity(level.len() * 4);
                for &[b, g, r, a] in level {
                    bytes.extend_from_slice(&[r, g, b, a])
                }
                mips.push(bytes);
            },
        )
        .map_err(|e| format!("Material color mips: {e}"))?;
        Ok(super::FMaterialTexture {
            extent: [width as u32, height as u32],
            srgb: true,
            mips,
        })
    }

    /// Sample a disjoint span of source texel centers into the compressor's BGRA layout.
    fn fill(
        &self,
        output: &mut [[u8; 4]],
        width: usize,
        height: usize,
        start: usize,
    ) -> Result<(), String> {
        let mut registers = [[0.; 3]; 64];
        for (y, row) in output.chunks_exact_mut(width).enumerate() {
            let v = ((start + y) as f32 + 0.5) / height as f32;
            for (x, pixel) in row.iter_mut().enumerate() {
                let uv = [(x as f32 + 0.5) / width as f32, v];
                let index = (start + y) * width + x;
                for (i, op) in self.code.iter().enumerate() {
                    let value = match *op {
                        FExpression::Sample {
                            texture,
                            output,
                            normal,
                            ..
                        } => {
                            let image = &self.images[texture];
                            FSourceTexture::select(image.texel(x, start + y), output, normal)
                        }
                        _ => op.evaluate(&registers[..i], &self.images, uv),
                    };
                    registers[i] = value;
                }
                let [r, g, b] = registers[self.output];
                if ![r, g, b].iter().all(|v| v.is_finite()) {
                    return Err(format!("Invalid color texel {index}"));
                }
                *pixel = ue_core::color::FLinearColor([r, g, b, 1.]).to_bgra()
            }
        }
        Ok(())
    }

    /// Fold a UV-only graph into immutable vertex attributes once per render section.
    pub fn sample(
        &self,
        coordinates: impl ExactSizeIterator<Item = [f32; 2]>,
    ) -> Result<Vec<Color>, String> {
        let mut registers = [[0.; 3]; 64];
        let mut colors = Vec::with_capacity(coordinates.len());
        for uv in coordinates {
            if !uv.iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid vertex UV {uv:?}"));
            }
            let color = self.texel(uv, &mut registers);
            if !color.iter().all(|v| v.is_finite()) {
                return Err(format!("Nonfinite base color at {uv:?}"));
            }
            colors.push(color.map(|v| v.clamp(0., 1.)));
        }
        Ok(colors)
    }
}
