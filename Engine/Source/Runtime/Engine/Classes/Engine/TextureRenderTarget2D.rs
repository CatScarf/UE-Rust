use crate::texture_render_target::UTextureRenderTarget;
use asset_registry::FPackageReader;
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, color::FLinearColor, float16::FFloat16};

/// Pixel format subset exposed by UTextureRenderTarget2D.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ETextureRenderTargetFormat {
    RtfR8 = 0,
    RtfRg8 = 1,
    RtfRgba8 = 2,
    RtfRgba8Srgb = 3,
    RtfR16f = 4,
    RtfRg16f = 5,
    RtfRgba16f = 6,
    RtfR32f = 7,
    RtfRg32f = 8,
    RtfRgba32f = 9,
    RtfRgb10A2 = 10,
}

impl ETextureRenderTargetFormat {
    const ALL: [Self; 11] = [
        Self::RtfR8,
        Self::RtfRg8,
        Self::RtfRgba8,
        Self::RtfRgba8Srgb,
        Self::RtfR16f,
        Self::RtfRg16f,
        Self::RtfRgba16f,
        Self::RtfR32f,
        Self::RtfRg32f,
        Self::RtfRgba32f,
        Self::RtfRgb10A2,
    ];

    /// Convert a Blueprint byte index to a typed render target pixel format.
    pub fn from_byte(byte: i32) -> Result<Self, String> {
        usize::try_from(byte)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
            .ok_or_else(|| format!("Unsupported render target format {byte}"))
    }

    /// Parse a reflected ETextureRenderTargetFormat enum name string.
    pub fn from_name(name: &str) -> Self {
        match name.rsplit("::").next().unwrap_or(name) {
            "RTF_R8" => Self::RtfR8,
            "RTF_RG8" => Self::RtfRg8,
            "RTF_RGBA8" => Self::RtfRgba8,
            "RTF_RGBA8_SRGB" => Self::RtfRgba8Srgb,
            "RTF_R16f" => Self::RtfR16f,
            "RTF_RG16f" => Self::RtfRg16f,
            "RTF_R32f" => Self::RtfR32f,
            "RTF_RG32f" => Self::RtfRg32f,
            "RTF_RGBA32f" => Self::RtfRgba32f,
            "RTF_RGB10A2" => Self::RtfRgb10A2,
            _ => Self::RtfRgba16f,
        }
    }

    /// Return true when the underlying format stores 16-bit or 32-bit floats.
    pub fn is_float(self) -> bool {
        (4..=9).contains(&(self as u8))
    }

    /// Return byte size per texel matching UE's GPixelFormats table.
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Self::RtfR8 => 1,
            Self::RtfRg8 | Self::RtfR16f => 2,
            Self::RtfRgba8
            | Self::RtfRgba8Srgb
            | Self::RtfRg16f
            | Self::RtfR32f
            | Self::RtfRgb10A2 => 4,
            Self::RtfRgba16f | Self::RtfRg32f => 8,
            Self::RtfRgba32f => 16,
        }
    }
}

/// Hardware MSAA sample counts supported by 2D render targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ETextureRenderTargetSampleCount {
    Rtsc1 = 0,
    Rtsc2 = 1,
    Rtsc4 = 2,
    Rtsc8 = 3,
}

impl ETextureRenderTargetSampleCount {
    /// Return the integer sample count matching GetNumFromRenderTargetSampleCount.
    pub fn count(self) -> u32 {
        1 << (self as u32)
    }
}

/// Texture sampler wrapping mode matching UE's TextureAddress enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ETextureAddress {
    Wrap,
    Clamp,
    Mirror,
}

impl ETextureAddress {
    /// Parse a reflected TextureAddress name into a strongly typed wrap mode.
    pub fn from_name(name: &str) -> Self {
        match name.rsplit("::").next().unwrap_or(name) {
            "TA_Clamp" => Self::Clamp,
            "TA_Mirror" => Self::Mirror,
            _ => Self::Wrap,
        }
    }

    /// Wrap or clamp a discrete texel coordinate inside [0, extent).
    fn index(self, i: isize, extent: u32) -> u32 {
        let n = extent.max(1) as isize;
        match self {
            Self::Wrap => i.rem_euclid(n) as u32,
            Self::Clamp => i.clamp(0, n - 1) as u32,
            Self::Mirror => {
                let p = i.rem_euclid(2 * n);
                if p < n {
                    p as u32
                } else {
                    (2 * n - 1 - p) as u32
                }
            }
        }
    }
}

/// Backing CPU/GPU-mirror surface storing linear texels and optional mip levels.
#[derive(Clone, Debug)]
pub struct FTextureRenderTarget2DResource {
    pub width: u32,
    pub height: u32,
    pub format: ETextureRenderTargetFormat,
    pub srgb: bool,
    pub address_x: ETextureAddress,
    pub address_y: ETextureAddress,
    pub num_mips: u32,
    pub pixels: Vec<[f32; 4]>,
    pub mips: Vec<Vec<[f32; 4]>>,
    pub clear_count: u64,
    pub draw_count: u64,
}

impl FTextureRenderTarget2DResource {
    /// Allocate and clear a 2D render target resource matching Unreal's layout.
    pub fn new(
        width: u32,
        height: u32,
        format: ETextureRenderTargetFormat,
        clear_color: [f32; 4],
        srgb: bool,
        auto_mips: bool,
    ) -> Result<Self, String> {
        let count = width
            .checked_mul(height)
            .filter(|&n| width > 0 && height > 0 && n <= 16_777_216)
            .ok_or_else(|| format!("Invalid render target dimensions {width}x{height}"))?
            as usize;
        let num_mips = if auto_mips {
            width.max(height).ilog2() + 1
        } else {
            1
        };
        let mut out = Self {
            width,
            height,
            format,
            srgb,
            address_x: ETextureAddress::Wrap,
            address_y: ETextureAddress::Wrap,
            num_mips,
            pixels: vec![clear_color; count],
            mips: Vec::new(),
            clear_count: 1,
            draw_count: 0,
        };
        out.update_mips();
        Ok(out)
    }

    /// Fill every base texel with a solid linear color and rebuild mips.
    pub fn clear(&mut self, color: [f32; 4]) {
        self.pixels.fill(color);
        self.clear_count += 1;
        self.update_mips();
    }

    /// Resize backing storage while clamping or resetting pixels cleanly.
    pub fn resize(&mut self, width: u32, height: u32, clear_color: [f32; 4]) -> Result<(), String> {
        let count = width
            .checked_mul(height)
            .filter(|&n| width > 0 && height > 0 && n <= 16_777_216)
            .ok_or_else(|| format!("Invalid resize dimensions {width}x{height}"))?
            as usize;
        self.width = width;
        self.height = height;
        if self.num_mips > 1 {
            self.num_mips = width.max(height).ilog2() + 1;
        }
        self.pixels = vec![clear_color; count];
        self.update_mips();
        Ok(())
    }

    /// Read a texel clamped to resource dimensions.
    pub fn get_pixel(&self, x: u32, y: u32) -> [f32; 4] {
        let xi = x.min(self.width.saturating_sub(1)) as usize;
        let yi = y.min(self.height.saturating_sub(1)) as usize;
        self.pixels
            .get(yi * self.width as usize + xi)
            .copied()
            .unwrap_or([0.; 4])
    }

    /// Write a masked/clamped linear texel matching the configured channel count.
    pub fn set_pixel(&mut self, x: u32, y: u32, rgba: [f32; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let val = match self.format {
            ETextureRenderTargetFormat::RtfR8
            | ETextureRenderTargetFormat::RtfR16f
            | ETextureRenderTargetFormat::RtfR32f => [rgba[0], 0., 0., 1.],
            ETextureRenderTargetFormat::RtfRg8
            | ETextureRenderTargetFormat::RtfRg16f
            | ETextureRenderTargetFormat::RtfRg32f => [rgba[0], rgba[1], 0., 1.],
            _ => rgba,
        };
        self.pixels[y as usize * self.width as usize + x as usize] = val;
    }

    /// Sample normalized UV coordinates with bilinear filtering and configured addressing.
    pub fn sample_bilinear(&self, uv: [f32; 2]) -> [f32; 4] {
        let u = uv[0] * self.width as f32 - 0.5;
        let v = uv[1] * self.height as f32 - 0.5;
        let x0 = u.floor() as isize;
        let y0 = v.floor() as isize;
        let fx = u - x0 as f32;
        let fy = v - y0 as f32;
        let ix0 = self.address_x.index(x0, self.width);
        let ix1 = self.address_x.index(x0 + 1, self.width);
        let iy0 = self.address_y.index(y0, self.height);
        let iy1 = self.address_y.index(y0 + 1, self.height);
        let c00 = self.get_pixel(ix0, iy0);
        let c10 = self.get_pixel(ix1, iy0);
        let c01 = self.get_pixel(ix0, iy1);
        let c11 = self.get_pixel(ix1, iy1);
        std::array::from_fn(|c| {
            let a = c00[c] + (c10[c] - c00[c]) * fx;
            let b = c01[c] + (c11[c] - c01[c]) * fx;
            a + (b - a) * fy
        })
    }

    /// Downsample mip0 recursively when automatic mip generation is enabled.
    pub fn update_mips(&mut self) {
        self.mips.clear();
        if self.num_mips <= 1 {
            return;
        }
        let (mut w, mut h) = (self.width as usize, self.height as usize);
        let mut prev = self.pixels.clone();
        while w > 1 || h > 1 {
            let nw = (w / 2).max(1);
            let nh = (h / 2).max(1);
            let mut next = Vec::with_capacity(nw * nh);
            for y in 0..nh {
                for x in 0..nw {
                    next.push(Self::box_sample(&prev, w, h, x * 2, y * 2));
                }
            }
            w = nw;
            h = nh;
            self.mips.push(next.clone());
            prev = next;
        }
    }

    /// Compute the 2x2 box average for one mip texel.
    fn box_sample(src: &[[f32; 4]], w: usize, h: usize, sx: usize, sy: usize) -> [f32; 4] {
        let mut sum = [0_f32; 4];
        for dy in 0..2 {
            let yy = (sy + dy).min(h - 1);
            for dx in 0..2 {
                let xx = (sx + dx).min(w - 1);
                let p = src[yy * w + xx];
                for c in 0..4 {
                    sum[c] += 0.25 * p[c];
                }
            }
        }
        sum
    }

    /// Encode linear texels into 8-bit RGBA bytes, applying sRGB transfer when configured.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for &px in &self.pixels {
            if self.srgb {
                let [b, g, r, a] = FLinearColor(px).to_bgra();
                out.extend_from_slice(&[r, g, b, a]);
            } else {
                for c in px {
                    out.push((c.clamp(0., 1.) * 255.).round() as u8);
                }
            }
        }
        out
    }

    /// Encode linear HDR texels into 16-bit half-float RGBA bytes for GPU upload.
    pub fn to_rgba16f(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 8);
        for &px in &self.pixels {
            for c in px {
                out.extend_from_slice(&FFloat16::encode(c, false).0.to_le_bytes());
            }
        }
        out
    }
}

/// 2D render target texture resource usable by materials, Canvas, and SceneCapture2D.
#[derive(Clone, Debug)]
pub struct UTextureRenderTarget2D {
    pub base: UTextureRenderTarget,
    pub size_x: u32,
    pub size_y: u32,
    pub clear_color: [f32; 4],
    pub render_target_format: ETextureRenderTargetFormat,
    pub sample_count: ETextureRenderTargetSampleCount,
    pub address_x: ETextureAddress,
    pub address_y: ETextureAddress,
    pub force_linear_gamma: bool,
    pub auto_generate_mips: bool,
    pub supports_uav: bool,
    pub resource: Option<FTextureRenderTarget2DResource>,
}

impl Default for UTextureRenderTarget2D {
    /// Construct a 1x1 RTF_RGBA16f render target matching Unreal defaults.
    fn default() -> Self {
        Self {
            base: UTextureRenderTarget::default(),
            size_x: 1,
            size_y: 1,
            clear_color: [0., 0., 0., 1.],
            render_target_format: ETextureRenderTargetFormat::RtfRgba16f,
            sample_count: ETextureRenderTargetSampleCount::Rtsc1,
            address_x: ETextureAddress::Wrap,
            address_y: ETextureAddress::Wrap,
            force_linear_gamma: true,
            auto_generate_mips: false,
            supports_uav: false,
            resource: None,
        }
    }
}

impl UTextureRenderTarget2D {
    /// Allocate and initialize a dynamic render target matching CreateRenderTarget2D.
    pub fn create(
        width: u32,
        height: u32,
        format: ETextureRenderTargetFormat,
        clear_color: [f32; 4],
        auto_mips: bool,
        support_uav: bool,
    ) -> Result<Self, String> {
        let mut rt = Self {
            size_x: width,
            size_y: height,
            clear_color,
            render_target_format: format,
            force_linear_gamma: format != ETextureRenderTargetFormat::RtfRgba8Srgb,
            auto_generate_mips: auto_mips,
            supports_uav: support_uav,
            ..Self::default()
        };
        rt.base.can_create_uav = support_uav;
        rt.base.srgb = rt.is_srgb();
        rt.update_resource(true)?;
        Ok(rt)
    }

    /// Return true when this render target stores gamma-encoded sRGB data.
    pub fn is_srgb(&self) -> bool {
        self.render_target_format == ETextureRenderTargetFormat::RtfRgba8Srgb
            || !self.force_linear_gamma
    }

    /// Compute GPU byte footprint matching CalcTextureMemorySizeEnum.
    pub fn calc_memory_bytes(&self) -> usize {
        self.size_x as usize * self.size_y as usize * self.render_target_format.bytes_per_pixel()
    }

    /// Rebuild or refresh backing pixel storage using ClearColor when requested.
    pub fn update_resource(&mut self, clear: bool) -> Result<(), String> {
        let mut res = FTextureRenderTarget2DResource::new(
            self.size_x,
            self.size_y,
            self.render_target_format,
            if clear {
                self.clear_color
            } else {
                [0., 0., 0., 1.]
            },
            self.is_srgb(),
            self.auto_generate_mips,
        )?;
        res.address_x = self.address_x;
        res.address_y = self.address_y;
        self.resource = Some(res);
        Ok(())
    }

    /// Free the active render target resource, matching ReleaseRenderTarget2D.
    pub fn release_resource(&mut self) {
        self.resource = None;
    }

    /// Resize the render target and its backing resource without losing metadata.
    pub fn resize_target(&mut self, width: u32, height: u32) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Err("RenderTarget dimensions must be positive".into());
        }
        self.size_x = width;
        self.size_y = height;
        if let Some(res) = &mut self.resource {
            res.resize(width, height, self.clear_color)?;
        }
        Ok(())
    }

    /// Load a serialized UTextureRenderTarget2D asset from versioned or registry tags.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Read render target: {e}"))?;
        let export = package
            .exports
            .iter()
            .find(|e| e.asset && package.object(e.class) == Ok("TextureRenderTarget2D"))
            .ok_or("Missing TextureRenderTarget2D export")?;
        if package.summary.flags & 0x2000 != 0 || export.script.is_empty() {
            return Self::from_registry_tags(bytes, &package);
        }
        let tags = FPropertyTag::read(bytes, &package, export)
            .map_err(|e| format!("Read TextureRenderTarget2D tags: {e}"))?;
        Self::from_tagged_export(&package, &tags)
    }

    /// Populate a render target from versioned package property tags.
    fn from_tagged_export(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut out = Self {
            base: UTextureRenderTarget::from_tags(package, tags)?,
            ..Self::default()
        };
        if let Some(tag) = tags.iter().find(|t| t.name == "SizeX") {
            out.size_x = FArchive::new(tag.data).i32("SizeX")?.max(1) as u32;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "SizeY") {
            out.size_y = FArchive::new(tag.data).i32("SizeY")?.max(1) as u32;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "RenderTargetFormat") {
            let v = package.names.resolve(&mut FArchive::new(tag.data))?;
            out.render_target_format = ETextureRenderTargetFormat::from_name(&v);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "AddressX") {
            out.address_x =
                ETextureAddress::from_name(&package.names.resolve(&mut FArchive::new(tag.data))?);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "AddressY") {
            out.address_y =
                ETextureAddress::from_name(&package.names.resolve(&mut FArchive::new(tag.data))?);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bAutoGenerateMips") {
            out.auto_generate_mips = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bForceLinearGamma") {
            out.force_linear_gamma = tag.flags & 16 != 0;
        } else {
            out.force_linear_gamma = !out.base.srgb;
        }
        out.update_resource(true)?;
        Ok(out)
    }

    /// Reconstruct unversioned TextureRenderTarget2D parameters from embedded asset tags.
    fn from_registry_tags(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let records = FPackageReader::records(bytes, &package.summary)
            .map_err(|e| format!("Read render target registry tags: {e}"))?;
        let map = records
            .iter()
            .find(|r| r.class_path.ends_with("TextureRenderTarget2D"))
            .ok_or("Missing TextureRenderTarget2D asset record")?;
        let mut out = Self {
            base: UTextureRenderTarget::from_asset_tags(&map.tags),
            ..Self::default()
        };
        if let Some(v) = map.tags.get("SizeX") {
            out.size_x = v.parse::<u32>().map_err(|e| format!("Tag SizeX: {e}"))?;
        }
        if let Some(v) = map.tags.get("SizeY") {
            out.size_y = v.parse::<u32>().map_err(|e| format!("Tag SizeY: {e}"))?;
        }
        if let Some(v) = map.tags.get("RenderTargetFormat") {
            out.render_target_format = ETextureRenderTargetFormat::from_name(v);
        }
        if let Some(v) = map.tags.get("AddressX") {
            out.address_x = ETextureAddress::from_name(v);
        }
        if let Some(v) = map.tags.get("AddressY") {
            out.address_y = ETextureAddress::from_name(v);
        }
        if let Some(v) = map.tags.get("bAutoGenerateMips") {
            out.auto_generate_mips = v.eq_ignore_ascii_case("true");
        }
        out.force_linear_gamma =
            out.render_target_format != ETextureRenderTargetFormat::RtfRgba8Srgb;
        out.update_resource(true)?;
        Ok(out)
    }
}
