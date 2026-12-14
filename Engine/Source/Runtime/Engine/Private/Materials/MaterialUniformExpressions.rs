use super::{FMaterialProgram, UTexture2D};

type Color = [f32; 3];

pub(super) struct FSourceTexture {
    package: String,
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
    linear: [f32; 256],
}

impl FSourceTexture {
    /// Keep source BGRA bytes and build a transfer table before bilinear interpolation.
    pub(super) fn decode(package: &str, bytes: &[u8]) -> Result<Self, String> {
        let (source, srgb) =
            UTexture2D::source_with_gamma(bytes).map_err(|e| format!("Source texture: {e}"))?;
        let image =
            image_wrapper::FImage::decode(&source).map_err(|e| format!("Decode source: {e}"))?;
        let (width, height) = (image.width, image.height);
        if width == 0 || height == 0 || width.checked_mul(height) != Some(image.pixels.len()) {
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
            package: package.to_owned(),
            width,
            height,
            pixels: image.pixels,
            linear,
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
        let mut rgba: [f32; 4] = std::array::from_fn(|i| {
            let top = a[i] + dx * (b[i] - a[i]);
            let bottom = c[i] + dx * (d[i] - c[i]);
            top + dy * (bottom - top)
        });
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

enum FExpression {
    Constant(Color),
    TexCoord([f32; 2]),
    Mask(usize, [usize; 3]),
    Arithmetic(u8, usize, usize),
    Absolute(usize),
    Saturate(usize),
    Lerp(usize, usize, usize),
    Sample {
        texture: usize,
        uv: usize,
        output: usize,
        normal: bool,
    },
}

impl FExpression {
    /// Reject varying view inputs before creating a cache shared by every animation frame.
    fn link([op, x, y, z]: [f32; 4], cursor: usize, images: usize) -> Result<Self, String> {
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
            8 if a < cursor => Self::Absolute(a),
            9 if a < cursor => Self::Saturate(a),
            10 if a < cursor && b < cursor && c < cursor => Self::Lerp(a, b, c),
            11 | 14 if a < cursor && b <= 4 && c < images => Self::Sample {
                texture: c,
                uv: a,
                output: b,
                normal: index == 14,
            },
            12 => Self::TexCoord([x, y]),
            1 | 2 | 13 => return Err(format!("Expression {cursor} varies with the view or pose")),
            _ => return Err(format!("Invalid register reference in expression {cursor}")),
        };
        Ok(value)
    }

    /// Evaluate one validated row in dependency order.
    fn evaluate(&self, r: &[Color], images: &[FSourceTexture], uv: [f32; 2]) -> Color {
        match *self {
            Self::Constant(value) => value,
            Self::TexCoord([u, v]) => [uv[0] * u, uv[1] * v, 0.],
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
            Self::Absolute(a) => r[a].map(f32::abs),
            Self::Saturate(a) => r[a].map(|x| x.clamp(0., 1.)),
            Self::Lerp(a, b, t) => std::array::from_fn(|i| r[a][i] + r[t][i] * (r[b][i] - r[a][i])),
            Self::Sample {
                texture,
                uv,
                output,
                normal,
            } => images[texture].sample(r[uv], output, normal),
        }
    }
}

pub struct FMaterialVertexColors {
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
        })
    }

    /// Return the live package bindings in compiler order for material inspection.
    pub fn textures(&self) -> impl Iterator<Item = &str> {
        self.images.iter().map(|image| image.package.as_str())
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
            for (i, op) in self.code.iter().enumerate() {
                let value = op.evaluate(&registers[..i], &self.images, uv);
                registers[i] = value;
            }
            let color = registers[self.output];
            if !color.iter().all(|v| v.is_finite()) {
                return Err(format!("Nonfinite base color at {uv:?}"));
            }
            colors.push(color.map(|v| v.clamp(0., 1.)));
        }
        Ok(colors)
    }
}
