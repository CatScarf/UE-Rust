use crate::data_set_accessor::load_half;

/// Pixel format subset supported by `UNDIRenderTargetSimCacheData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENDIRenderTargetPixelFormat {
    #[default]
    Unknown,
    FloatRGBA,
    G16R16F,
    G16R16FFilter,
    R32Float,
}

impl ENDIRenderTargetPixelFormat {
    /// Return UE pixel format name matching `GPixelFormats[Format].Name`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "PF_Unknown",
            Self::FloatRGBA => "PF_FloatRGBA",
            Self::G16R16F => "PF_G16R16F",
            Self::G16R16FFilter => "PF_G16R16F_FILTER",
            Self::R32Float => "PF_R32_FLOAT",
        }
    }

    /// Return bytes per pixel block matching `GPixelFormats[Format].BlockBytes`.
    pub fn block_bytes(self) -> usize {
        match self {
            Self::Unknown => 0,
            Self::FloatRGBA => 8,
            Self::G16R16F | Self::G16R16FFilter | Self::R32Float => 4,
        }
    }
}

/// Return true when `format` can be converted to `FLinearColor` matching `CanConvertPixelFormat`.
pub fn can_convert_pixel_format(format: ENDIRenderTargetPixelFormat) -> bool {
    matches!(
        format,
        ENDIRenderTargetPixelFormat::FloatRGBA
            | ENDIRenderTargetPixelFormat::G16R16F
            | ENDIRenderTargetPixelFormat::G16R16FFilter
    )
}

/// Decode one packed half-float pixel into linear `[R, G, B, A]` matching `ConvertPixel`.
pub fn convert_pixel(source: &[u8], format: ENDIRenderTargetPixelFormat) -> [f32; 4] {
    match format {
        ENDIRenderTargetPixelFormat::FloatRGBA if source.len() >= 8 => [
            load_half(u16::from_le_bytes([source[0], source[1]])),
            load_half(u16::from_le_bytes([source[2], source[3]])),
            load_half(u16::from_le_bytes([source[4], source[5]])),
            load_half(u16::from_le_bytes([source[6], source[7]])),
        ],
        ENDIRenderTargetPixelFormat::G16R16F | ENDIRenderTargetPixelFormat::G16R16FFilter
            if source.len() >= 4 =>
        {
            [
                load_half(u16::from_le_bytes([source[0], source[1]])),
                load_half(u16::from_le_bytes([source[2], source[3]])),
                0.0,
                1.0,
            ]
        }
        _ => [0.0, 0.0, 0.0, 1.0],
    }
}

/// Cached render-target frame metadata and bulk storage matching `FNDIRenderTargetSimCacheFrame`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIRenderTargetSimCacheFrame {
    pub size: [usize; 3],
    pub format: ENDIRenderTargetPixelFormat,
    pub uncompressed_size: usize,
    pub compressed_size: usize,
    pub bulk_data: Vec<u8>,
}

/// Render-target SimCache payload matching UE `UNDIRenderTargetSimCacheData`.
#[derive(Clone, Debug, Default)]
pub struct UNDIRenderTargetSimCacheData {
    pub compression_type: String,
    pub frames: Vec<FNDIRenderTargetSimCacheFrame>,
    pub cached_pixel_frames: Vec<Option<Vec<u8>>>,
}

impl UNDIRenderTargetSimCacheData {
    /// Return true when `frame_index` contains non-empty pixel data (`HasPixelData`).
    pub fn has_pixel_data(&self, frame_index: usize) -> bool {
        self.frames
            .get(frame_index)
            .is_some_and(|f| f.uncompressed_size > 0)
    }

    /// Return cached texture dimensions for `frame_index` (`GetTextureSize`).
    pub fn get_texture_size(&self, frame_index: usize) -> [usize; 3] {
        self.frames.get(frame_index).map_or([0, 0, 0], |f| f.size)
    }

    /// Return cached pixel format for `frame_index` (`GetTextureFormat`).
    pub fn get_texture_format(&self, frame_index: usize) -> ENDIRenderTargetPixelFormat {
        self.frames
            .get(frame_index)
            .map_or(ENDIRenderTargetPixelFormat::Unknown, |f| f.format)
    }

    /// Store uncompressed pixel bytes for `frame_index` matching `SetPixelData`.
    pub fn set_pixel_data(
        &mut self,
        frame_index: usize,
        size: [usize; 3],
        format: ENDIRenderTargetPixelFormat,
        pixel_data: &[u8],
    ) {
        self.release_all_pixel_data();
        if self.frames.len() <= frame_index {
            self.frames
                .resize_with(frame_index + 1, FNDIRenderTargetSimCacheFrame::default);
        }
        let frame = &mut self.frames[frame_index];
        frame.size = size;
        frame.format = format;
        frame.uncompressed_size = pixel_data.len();
        frame.compressed_size = 0;
        frame.bulk_data = pixel_data.to_vec();
    }

    /// Return uncompressed frame pixel bytes matching `GetPixelData(FrameIndex)`.
    pub fn get_pixel_data(&mut self, frame_index: usize) -> Vec<u8> {
        let Some(frame) = self.frames.get(frame_index) else {
            return Vec::new();
        };
        if self.cached_pixel_frames.len() < self.frames.len() {
            self.cached_pixel_frames.resize(self.frames.len(), None);
        }
        if self.cached_pixel_frames[frame_index].is_none() {
            self.cached_pixel_frames[frame_index] = Some(frame.bulk_data.clone());
        }
        self.cached_pixel_frames[frame_index]
            .clone()
            .unwrap_or_default()
    }

    /// Copy frame pixel bytes into a strided destination buffer matching `GetPixelData(FrameIndex, Dest, RowPitch, SlicePitch)`.
    pub fn get_pixel_data_strided(
        &mut self,
        frame_index: usize,
        dest: &mut [u8],
        dest_row_pitch: usize,
        dest_slice_pitch: usize,
    ) -> Result<(), String> {
        let Some(frame) = self.frames.get(frame_index).cloned() else {
            return Ok(());
        };
        let src = self.get_pixel_data(frame_index);
        let block_bytes = frame.format.block_bytes();
        let src_row_pitch = frame.size[0] * block_bytes;
        let src_slice_pitch = frame.size[1] * src_row_pitch;

        if dest_row_pitch == src_row_pitch
            && (frame.size[2] == 1 || dest_slice_pitch == src_slice_pitch)
        {
            if dest.len() < src.len() {
                return Err("Destination buffer smaller than uncompressed frame".to_string());
            }
            dest[..src.len()].copy_from_slice(&src);
            return Ok(());
        }

        let mut src_off = 0usize;
        for slice in 0..frame.size[2] {
            let mut dst_off = slice * dest_slice_pitch;
            for _row in 0..frame.size[1] {
                if dst_off + src_row_pitch > dest.len() || src_off + src_row_pitch > src.len() {
                    return Err("Strided render target copy out of bounds".to_string());
                }
                dest[dst_off..dst_off + src_row_pitch]
                    .copy_from_slice(&src[src_off..src_off + src_row_pitch]);
                src_off += src_row_pitch;
                dst_off += dest_row_pitch;
            }
        }
        Ok(())
    }

    /// Compare one cached frame against `other` within tolerance matching `CompareFrame`.
    pub fn compare_frame(
        &mut self,
        other: &mut Self,
        frame_index: usize,
        tolerance: Option<f32>,
    ) -> Result<(), String> {
        if self.has_pixel_data(frame_index) != other.has_pixel_data(frame_index) {
            return Err("HasPixelData mismatched between caches".to_string());
        }
        let lhs_size = self.get_texture_size(frame_index);
        let rhs_size = other.get_texture_size(frame_index);
        if lhs_size != rhs_size {
            return Err(format!(
                "TextureSizes ({}x{}x{} & {}x{}x{}) mismatched between caches",
                lhs_size[0], lhs_size[1], lhs_size[2], rhs_size[0], rhs_size[1], rhs_size[2]
            ));
        }
        let lhs_fmt = self.get_texture_format(frame_index);
        let rhs_fmt = other.get_texture_format(frame_index);
        if lhs_fmt != rhs_fmt {
            return Err(format!(
                "PixelFormats ({} & {}) mismatched between caches",
                lhs_fmt.name(),
                rhs_fmt.name()
            ));
        }
        if !can_convert_pixel_format(lhs_fmt) {
            return Err(format!(
                "PixelFormat ({}) is not supported for comparison",
                lhs_fmt.name()
            ));
        }
        let lhs_data = self.get_pixel_data(frame_index);
        let rhs_data = other.get_pixel_data(frame_index);
        if lhs_data.len() != rhs_data.len() {
            return Err("Arraysize mismatch between caches".to_string());
        }
        let tol = tolerance.unwrap_or(1.0e-3);
        let block_bytes = lhs_fmt.block_bytes();
        let pixel_count = lhs_data.len() / block_bytes;
        for i in 0..pixel_count {
            let off = i * block_bytes;
            let lp = convert_pixel(&lhs_data[off..off + block_bytes], lhs_fmt);
            let rp = convert_pixel(&rhs_data[off..off + block_bytes], rhs_fmt);
            if lp.iter().zip(&rp).any(|(a, b)| (a - b).abs() > tol) {
                let px = i % lhs_size[0].max(1);
                let py = (i / lhs_size[0].max(1)) % lhs_size[1].max(1);
                let pz = i / (lhs_size[0].max(1) * lhs_size[1].max(1));
                return Err(format!(
                    "Pixel ({px}x{py}x{pz}) is different ({lp:?}) vs ({rp:?})"
                ));
            }
        }
        Ok(())
    }

    /// Serialize frame metadata to JSON matching `FrameToJson`.
    pub fn frame_to_json(
        &self,
        frame_index: usize,
        filename_prefix: Option<&str>,
    ) -> Option<String> {
        if !self.has_pixel_data(frame_index) {
            return None;
        }
        let f = &self.frames[frame_index];
        let tex_field = match (filename_prefix, f.format) {
            (Some(prefix), ENDIRenderTargetPixelFormat::FloatRGBA) => {
                format!(",\"TextureData\":\"{prefix}.exr\"")
            }
            _ => String::new(),
        };
        Some(format!(
            "{{\"CompressionType\":\"{}\",\"PixelFormat\":\"{}\",\"CompressedSize\":{},\"UncompressedSize\":{},\"SizeX\":{},\"SizeY\":{},\"SizeZ\":{}{}}}",
            self.compression_type,
            f.format.name(),
            f.compressed_size,
            f.uncompressed_size,
            f.size[0],
            f.size[1],
            f.size[2],
            tex_field
        ))
    }

    /// Release one cached frame copy matching `ReleasePixelData`.
    pub fn release_pixel_data(&mut self, frame_index: usize) {
        if let Some(slot) = self.cached_pixel_frames.get_mut(frame_index) {
            *slot = None;
        }
    }

    /// Release all cached frame copies matching `ReleaseAllPixelData`.
    pub fn release_all_pixel_data(&mut self) {
        self.cached_pixel_frames.clear();
    }
}
