use crate::canvas_render_target_2d::{FDrawToRenderTargetContext, UCanvas};
use crate::material_compiler::{EBlendMode, FMaterialProgram};
use crate::materials::FMaterialParameterValue;
use crate::texture_render_target_2d::{
    ETextureRenderTargetFormat, FTextureRenderTarget2DResource, UTextureRenderTarget2D,
};
use std::collections::BTreeMap;

/// Read-only texture view unified across runtime render targets and baked material assets.
struct FRenderTextureView {
    width: u32,
    height: u32,
    srgb: bool,
    texels: Vec<[f32; 4]>,
}

impl FRenderTextureView {
    /// Wrap a render target resource snapshot into a samplable linear view.
    fn from_rt(res: &FTextureRenderTarget2DResource) -> Self {
        Self {
            width: res.width.max(1),
            height: res.height.max(1),
            srgb: false,
            texels: res.pixels.clone(),
        }
    }

    /// Decode mip0 bytes of a compiled material texture resource into linear texels.
    fn from_material_texture(program: &FMaterialProgram, offset: usize) -> Result<Self, String> {
        let tex = program.texture_resource(offset)?;
        let raw = tex.mips.first().ok_or("Empty material texture mip0")?;
        let count = tex.extent[0] as usize * tex.extent[1] as usize;
        if raw.len() != count * 4 {
            return Err(format!(
                "Unexpected material texture byte length {}",
                raw.len()
            ));
        }
        let mut texels = Vec::with_capacity(count);
        for px in raw.as_chunks::<4>().0 {
            let to_linear = |v: u8| {
                let f = f32::from(v) / 255.;
                if !tex.srgb {
                    f
                } else if f <= 0.04045 {
                    f / 12.92
                } else {
                    ((f + 0.055) / 1.055).powf(2.4)
                }
            };
            texels.push([
                to_linear(px[0]),
                to_linear(px[1]),
                to_linear(px[2]),
                f32::from(px[3]) / 255.,
            ]);
        }
        Ok(Self {
            width: tex.extent[0].max(1),
            height: tex.extent[1].max(1),
            srgb: tex.srgb,
            texels,
        })
    }

    /// Sample normalized UV coordinates using wrapped bilinear interpolation.
    fn sample(&self, uv: [f32; 2]) -> [f32; 4] {
        let w = self.width as isize;
        let h = self.height as isize;
        let u = uv[0].rem_euclid(1.) * self.width as f32 - 0.5;
        let v = uv[1].rem_euclid(1.) * self.height as f32 - 0.5;
        let x0 = u.floor() as isize;
        let y0 = v.floor() as isize;
        let fx = u - x0 as f32;
        let fy = v - y0 as f32;
        let at = |x: isize, y: isize| -> [f32; 4] {
            let xi = x.rem_euclid(w) as usize;
            let yi = y.rem_euclid(h) as usize;
            self.texels
                .get(yi * self.width as usize + xi)
                .copied()
                .unwrap_or([0.; 4])
        };
        let (c00, c10, c01, c11) = (
            at(x0, y0),
            at(x0 + 1, y0),
            at(x0, y0 + 1),
            at(x0 + 1, y0 + 1),
        );
        std::array::from_fn(|i| {
            let a = c00[i] + (c10[i] - c00[i]) * fx;
            let b = c01[i] + (c11[i] - c01[i]) * fx;
            a + (b - a) * fy
        })
    }
}

/// CPU shader evaluation table binding compiled program texture offsets to live resources.
struct FProgramEvalContext<'a> {
    program: &'a FMaterialProgram,
    textures: BTreeMap<usize, FRenderTextureView>,
    width: f32,
    height: f32,
    time: f32,
}

impl<'a> FProgramEvalContext<'a> {
    /// Prepare material textures and apply dynamic render target or parameter overrides.
    fn new(
        program: &'a FMaterialProgram,
        rt_overrides: &BTreeMap<String, &UTextureRenderTarget2D>,
        width: u32,
        height: u32,
        time: f32,
    ) -> Result<Self, String> {
        let mut textures = BTreeMap::new();
        for offset in program.texture_bindings()? {
            let override_rt = program
                .texture_parameters
                .get(&offset)
                .and_then(|name| {
                    rt_overrides
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(name))
                        .map(|(_, rt)| *rt)
                })
                .and_then(|rt| rt.resource.as_ref());
            let view = match override_rt {
                Some(res) => FRenderTextureView::from_rt(res),
                None => FRenderTextureView::from_material_texture(program, offset)?,
            };
            textures.insert(offset, view);
        }
        Ok(Self {
            program,
            textures,
            width: width.max(1) as f32,
            height: height.max(1) as f32,
            time,
        })
    }

    /// Evaluate the material graph at normalized UV coordinates into linear RGBA.
    fn eval_uv(&self, uv: [f32; 2]) -> [f32; 4] {
        let n = self.program.instructions.len();
        let mut regs = vec![[0_f32; 4]; n];
        for (i, &row) in self.program.instructions.iter().enumerate() {
            regs[i] = self.eval_instruction(row, &regs, uv);
        }
        let rgb_reg = self.program.emissive_output.unwrap_or(self.program.color);
        let rgb = regs.get(rgb_reg).copied().unwrap_or([0.; 4]);
        let a = self
            .program
            .opacity_output
            .and_then(|r| regs.get(r))
            .map_or(1., |v| v[0]);
        let _ = self.textures.values().next().map(|t| t.srgb);
        [rgb[0], rgb[1], rgb[2], a]
    }

    /// Evaluate one compiled instruction row against prior register values.
    fn eval_instruction(&self, row: [f32; 4], regs: &[[f32; 4]], uv: [f32; 2]) -> [f32; 4] {
        let op = row[0] as u8;
        let (x, y, z) = (row[1], row[2], row[3]);
        let r = |idx: f32| regs.get(idx as usize).copied().unwrap_or([0.; 4]);
        match op {
            0 => [x, y, z, 0.],
            1 => [uv[0] * 1000., uv[1] * 1000., 0., 0.],
            2 | 41 | 46 => [0., 0., 1., 0.],
            3 => Self::eval_swizzle(r(x), y as usize, z as usize),
            4..=7 => Self::eval_arith(op, r(x), r(y)),
            8 => r(x).map(f32::abs),
            9 => r(x).map(|v| v.clamp(0., 1.)),
            10 => Self::eval_lerp(r(x), r(y), r(z)),
            11 | 14 | 76..=79 => self.eval_texture(op, r(x), y as usize, z as usize),
            12 => [uv[0] * x, uv[1] * y, 0., 0.],
            21..=25 => Self::eval_quantize(op, r(x)),
            27 => Self::eval_clamp(r(x), r(y), r(z)),
            28 => {
                let (a, b) = (r(x), r(y));
                [a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; 4]
            }
            29 => [if y > 0. { self.time % y } else { self.time }; 4],
            30 => r(x).map(f32::sin),
            31 => r(x).map(f32::cos),
            32 => Self::normalize3(r(x)),
            33 => Self::eval_pow(r(x), r(y)),
            34 => Self::eval_sphere_mask(r(x), r(y), r(z)),
            45 => {
                let (a, b) = (r(x), r(y));
                [(a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]); 4]
            }
            50 => r(x).map(|v| v.max(0.).sqrt()),
            54..=62 | 70 | 71 | 87..=90 => self.eval_extended(op, [x, y, z], regs),
            64 => Self::eval_screen_pos(x, uv, self.width, self.height),
            65 => Self::eval_view_size(x, self.width, self.height),
            _ => r(x),
        }
    }

    /// Extract swizzled or masked scalar components from a register vector.
    fn eval_swizzle(a: [f32; 4], c0: usize, c1: usize) -> [f32; 4] {
        let p = a[c0.min(3)];
        let q = a[c1.min(3)];
        [p, q, p, a[3]]
    }

    /// Execute component-wise add, subtract, multiply, and safe divide.
    fn eval_arith(op: u8, a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|i| match op {
            4 => a[i] + b[i],
            5 => a[i] - b[i],
            6 => a[i] * b[i],
            _ => a[i] / (b[i].abs().max(1e-8) * if b[i] >= 0. { 1. } else { -1. }),
        })
    }

    /// Interpolate components of a toward b by t.
    fn eval_lerp(a: [f32; 4], b: [f32; 4], t: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t[i])
    }

    /// Apply rounding/truncation unary math intrinsics.
    fn eval_quantize(op: u8, a: [f32; 4]) -> [f32; 4] {
        a.map(|v| match op {
            21 => v.ceil(),
            22 => v.floor(),
            23 => v.fract(),
            24 => v.round(),
            _ => v.trunc(),
        })
    }

    /// Clamp register values between min and max bounds.
    fn eval_clamp(a: [f32; 4], low: [f32; 4], high: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|i| a[i].clamp(low[i], high[i]))
    }

    /// Compute positive-base power component-wise.
    fn eval_pow(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|i| a[i].max(0.).powf(b[i]))
    }

    /// Compute UE SphereMask falloff between vector delta, radius, and hardness.
    fn eval_sphere_mask(delta: [f32; 4], radius: [f32; 4], hardness: [f32; 4]) -> [f32; 4] {
        let len = delta[0].hypot(delta[1]).hypot(delta[2]);
        let v = ((1. - len / radius[0].max(1e-5)) / (1. - hardness[0]).max(1e-5)).clamp(0., 1.);
        [v; 4]
    }

    /// Compute ScreenPosition / SvPosition vectors for render-target pixel evaluation.
    fn eval_screen_pos(x: f32, uv: [f32; 2], width: f32, height: f32) -> [f32; 4] {
        if x == 0. {
            [uv[0], uv[1], 0., 0.]
        } else {
            [uv[0] * width, uv[1] * height, 0., 0.]
        }
    }

    /// Compute ViewSize or InvViewSize vectors for render-target pixel evaluation.
    fn eval_view_size(x: f32, width: f32, height: f32) -> [f32; 4] {
        if x == 0. {
            [width, height, 0., 0.]
        } else {
            [1. / width, 1. / height, 0., 0.]
        }
    }

    /// Normalize the XYZ vector components cleanly with zero fallback.
    fn normalize3(a: [f32; 4]) -> [f32; 4] {
        let len = a[0].hypot(a[1]).hypot(a[2]);
        if len > 1e-8 {
            [a[0] / len, a[1] / len, a[2] / len, 0.]
        } else {
            [0.; 4]
        }
    }

    /// Sample bound texture slot and select RGB or single-channel swizzle.
    fn eval_texture(&self, op: u8, uv: [f32; 4], channel: usize, slot: usize) -> [f32; 4] {
        let mut s = self
            .textures
            .get(&slot)
            .map_or([0.; 4], |t| t.sample([uv[0], uv[1]]));
        if op == 14 {
            s = [s[0] * 2. - 1., s[1] * 2. - 1., s[2] * 2. - 1., s[3]];
        }
        if op >= 76 {
            let idx = usize::from(op - 76).min(3);
            return [if s[idx] >= 0.5 { 1. } else { 0. }; 4];
        }
        match channel {
            1 => [s[0], s[0], s[0], s[3]],
            2 => [s[1], s[1], s[1], s[3]],
            3 => [s[2], s[2], s[2], s[3]],
            4 => [s[3], s[3], s[3], s[3]],
            _ => s,
        }
    }

    /// Handle extended scalar/vector/noise/step operations.
    fn eval_extended(&self, op: u8, [x, y, z]: [f32; 3], regs: &[[f32; 4]]) -> [f32; 4] {
        let r = |idx: f32| regs.get(idx as usize).copied().unwrap_or([0.; 4]);
        let (a, b, t) = (r(x), r(y), r(z));
        match op {
            54 => std::array::from_fn(|i| if b[i].abs() > 1e-8 { a[i] % b[i] } else { 0. }),
            55 => {
                if a[0] > 0. {
                    b
                } else {
                    t
                }
            }
            56 => std::array::from_fn(|i| a[i].min(b[i])),
            57 => std::array::from_fn(|i| a[i].max(b[i])),
            58 => [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
                0.,
            ],
            61 => a.map(|v| {
                if v > 0. {
                    1.
                } else if v < 0. {
                    -1.
                } else {
                    0.
                }
            }),
            62 => [a[0].hypot(a[1]).hypot(a[2]); 4],
            70 => [a[3]; 4],
            71 => match z as u8 {
                0 => [a[0], a[1], a[2], b[0]],
                1 => [a[0], a[1], b[0], b[1]],
                _ => [a[0], b[0], b[1], b[2]],
            },
            87 => std::array::from_fn(|i| if b[i] >= a[i] { 1. } else { 0. }),
            88 => [1.; 4],
            89 => {
                let p = [a[0], a[1], a[2]];
                let v = (p[0].sin() * 12.9898 + p[1].cos() * 78.233 + p[2] * 37.719)
                    .sin()
                    .fract();
                [v.abs(); 4]
            }
            90 => a,
            _ => a,
        }
    }
}

/// Blueprint rendering function library mirroring UKismetRenderingLibrary.
pub struct UKismetRenderingLibrary;

impl UKismetRenderingLibrary {
    /// Allocate and clear a runtime UTextureRenderTarget2D matching Unreal defaults.
    pub fn create_render_target_2d(
        width: i32,
        height: i32,
        format: ETextureRenderTargetFormat,
        clear_color: [f32; 4],
        auto_generate_mip_maps: bool,
        support_uavs: bool,
    ) -> Result<UTextureRenderTarget2D, String> {
        if width <= 0 || height <= 0 {
            return Err(format!(
                "CreateRenderTarget2D: non-positive size {width}x{height}"
            ));
        }
        UTextureRenderTarget2D::create(
            width as u32,
            height as u32,
            format,
            clear_color,
            auto_generate_mip_maps,
            support_uavs,
        )
    }

    /// Fill an active render target's buffer with ClearColor and rebuild mips.
    pub fn clear_render_target_2d(
        target: &mut UTextureRenderTarget2D,
        clear_color: [f32; 4],
    ) -> Result<(), String> {
        let res = target
            .resource
            .as_mut()
            .ok_or("ClearRenderTarget2D: render target resource is released")?;
        res.clear(clear_color);
        Ok(())
    }

    /// Free the active render target resource, matching ReleaseRenderTarget2D.
    pub fn release_render_target_2d(target: &mut UTextureRenderTarget2D) {
        target.release_resource();
    }

    /// Resize a live 2D render target resource to positive dimensions.
    pub fn resize_render_target_2d(
        target: &mut UTextureRenderTarget2D,
        width: i32,
        height: i32,
    ) -> Result<(), String> {
        if width <= 0 || height <= 0 {
            return Err(format!(
                "ResizeRenderTarget2D: invalid size {width}x{height}"
            ));
        }
        target.resize_target(width as u32, height as u32)
    }

    /// Begin a Canvas drawing scope over an initialized UTextureRenderTarget2D.
    pub fn begin_draw_canvas_to_render_target(
        target: &UTextureRenderTarget2D,
        id: i32,
    ) -> Result<(UCanvas, (u32, u32), FDrawToRenderTargetContext), String> {
        if target.resource.is_none() {
            return Err("BeginDrawCanvasToRenderTarget: target resource released".into());
        }
        let canvas = UCanvas {
            size_x: target.size_x,
            size_y: target.size_y,
            render_target_id: id,
            draw_calls: 0,
        };
        let context = FDrawToRenderTargetContext {
            render_target_id: id,
            active: true,
        };
        Ok((canvas, (target.size_x, target.size_y), context))
    }

    /// Flush Canvas draws and regenerate target mip levels at scope end.
    pub fn end_draw_canvas_to_render_target(
        target: &mut UTextureRenderTarget2D,
        context: &mut FDrawToRenderTargetContext,
    ) {
        context.active = false;
        if let Some(res) = &mut target.resource {
            res.update_mips();
        }
    }

    /// Rasterize a full-screen quad of a compiled material into a UTextureRenderTarget2D.
    pub fn draw_material_to_render_target(
        target: &mut UTextureRenderTarget2D,
        program: &FMaterialProgram,
        parameters: &BTreeMap<String, FMaterialParameterValue>,
        rt_textures: &BTreeMap<String, &UTextureRenderTarget2D>,
        time: f32,
    ) -> Result<(), String> {
        let updated = program.with_parameters(parameters)?;
        let active = updated.as_ref().unwrap_or(program);
        let ctx =
            FProgramEvalContext::new(active, rt_textures, target.size_x, target.size_y, time)?;
        let blend = active.blend;
        let res = target
            .resource
            .as_mut()
            .ok_or("DrawMaterialToRenderTarget: released render target")?;
        let (w, h) = (res.width, res.height);
        for y in 0..h {
            let v = (y as f32 + 0.5) / h as f32;
            for x in 0..w {
                let u = (x as f32 + 0.5) / w as f32;
                let src = ctx.eval_uv([u, v]);
                let out = Self::blend_draw(blend, src, res.get_pixel(x, y));
                res.set_pixel(x, y, out);
            }
        }
        res.draw_count += 1;
        res.update_mips();
        Ok(())
    }

    /// Rasterize a material-backed canvas quad onto a render target with live shader evaluation.
    #[allow(clippy::too_many_arguments)]
    pub fn canvas_draw_material(
        canvas: &mut UCanvas,
        target: &mut UTextureRenderTarget2D,
        program: &FMaterialProgram,
        parameters: &BTreeMap<String, FMaterialParameterValue>,
        rt_textures: &BTreeMap<String, &UTextureRenderTarget2D>,
        screen_position: [f32; 2],
        screen_size: [f32; 2],
        coord_position: [f32; 2],
        coord_size: [f32; 2],
        rotation: f32,
        pivot: [f32; 2],
        time: f32,
    ) -> Result<(), String> {
        let updated = program.with_parameters(parameters)?;
        let active = updated.as_ref().unwrap_or(program);
        let ctx =
            FProgramEvalContext::new(active, rt_textures, target.size_x, target.size_y, time)?;
        canvas.k2_draw_material(
            target,
            screen_position,
            screen_size,
            coord_position,
            coord_size,
            rotation,
            pivot,
            |uv| ctx.eval_uv(uv),
        )
    }

    /// Blend evaluated material output over the existing render target texel.
    fn blend_draw(mode: EBlendMode, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
        match mode {
            EBlendMode::Additive => [
                dst[0] + src[0],
                dst[1] + src[1],
                dst[2] + src[2],
                dst[3].max(src[3]),
            ],
            EBlendMode::Translucent => {
                let a = src[3].clamp(0., 1.);
                [
                    dst[0] * (1. - a) + src[0] * a,
                    dst[1] * (1. - a) + src[1] * a,
                    dst[2] * (1. - a) + src[2] * a,
                    (dst[3] * (1. - a) + a).clamp(0., 1.),
                ]
            }
            _ => src,
        }
    }
}
