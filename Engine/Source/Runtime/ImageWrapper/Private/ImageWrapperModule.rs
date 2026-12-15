use std::io::Cursor;
use ue_core::thumbnail::{EThumbnailPayload, FObjectThumbnail};

pub struct FImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl FImage {
    /// Decode a bounded thumbnail into straight-alpha BGRA samples.
    pub fn decode(input: &FObjectThumbnail) -> Result<Self, String> {
        if !(1..=4096).contains(&input.width) || !(1..=4096).contains(&input.height) {
            return Err(format!(
                "Unsupported thumbnail dimensions {}x{}",
                input.width, input.height
            ));
        }
        let count = input.width * input.height;
        let mut pixels = match input.encoding {
            EThumbnailPayload::Jpeg => {
                Self::jpeg(input).map_err(|e| format!("JPEG decode failed: {e}"))?
            }
            EThumbnailPayload::Png => {
                Self::decode_png(&input.compressed, Some((input.width, input.height)))
                    .map_err(|e| format!("PNG decode failed: {e}"))?
                    .pixels
            }
            EThumbnailPayload::Bgra8 if input.compressed.len() == count * 4 => {
                input.compressed.as_chunks::<4>().0.to_vec()
            }
            EThumbnailPayload::Gray8 if input.compressed.len() == count => {
                input.compressed.iter().map(|&v| [v, v, v, 255]).collect()
            }
            kind => {
                return Err(format!(
                    "Invalid {kind:?} payload length {}",
                    input.compressed.len()
                ));
            }
        };
        if pixels.len() != input.width * input.height {
            return Err("Unexpected decoded image size".into());
        }
        if input.swap_red_blue {
            for pixel in &mut pixels {
                pixel.swap(0, 2);
            }
        }
        Ok(Self {
            width: input.width,
            height: input.height,
            pixels,
        })
    }

    /// Check JPEG dimensions before decoding color or monochrome samples.
    fn jpeg(input: &FObjectThumbnail) -> Result<Vec<[u8; 4]>, String> {
        let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(&input.compressed));
        decoder.set_max_decoding_buffer_size(input.width * input.height * 4);
        decoder
            .read_info()
            .map_err(|e| format!("Invalid JPEG header: {e}"))?;
        let info = decoder.info().ok_or("Missing JPEG metadata")?;
        if (info.width as usize, info.height as usize) != (input.width, input.height) {
            return Err("JPEG dimensions disagree with package".into());
        }
        let bytes = decoder
            .decode()
            .map_err(|e| format!("JPEG samples failed: {e}"))?;
        match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => Ok(bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| [p[2], p[1], p[0], 255])
                .collect()),
            jpeg_decoder::PixelFormat::L8 => Ok(bytes.iter().map(|&v| [v, v, v, 255]).collect()),
            other => Err(format!("Unsupported JPEG format {other:?}")),
        }
    }

    /// Expand palettes and normalize native PNG thumbnail samples to eight bits.
    pub fn decode_png(bytes: &[u8], expected: Option<(usize, usize)>) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder
            .read_info()
            .map_err(|e| format!("Invalid PNG header: {e}"))?;
        let info = reader.info();
        let (width, height) = (info.width as usize, info.height as usize);
        if width == 0 || height == 0 || width.checked_mul(height).is_none_or(|n| n > 4096 * 4096) {
            return Err(format!("Invalid PNG size {width}x{height}"));
        }
        if expected.is_some_and(|extent| extent != (width, height)) {
            return Err("PNG dimensions disagree with package".into());
        }
        let mut buffer = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or("PNG exceeds addressable memory")?
        ];
        let output = reader
            .next_frame(&mut buffer)
            .map_err(|e| format!("PNG samples failed: {e}"))?;
        if output.width as usize != width || output.height as usize != height {
            return Err("PNG frame extent disagrees with image header".into());
        }
        let bytes = &buffer[..output.buffer_size()];
        let pixels = match output.color_type {
            png::ColorType::Rgba => Ok(bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [p[2], p[1], p[0], p[3]])
                .collect()),
            png::ColorType::Rgb => Ok(bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| [p[2], p[1], p[0], 255])
                .collect()),
            png::ColorType::GrayscaleAlpha => Ok(bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| [p[0], p[0], p[0], p[1]])
                .collect()),
            png::ColorType::Grayscale => Ok(bytes.iter().map(|&v| [v, v, v, 255]).collect()),
            other => Err(format!("Unexpected PNG format {other:?}")),
        }
        .map_err(|e| format!("PNG pixel conversion: {e}"))?;
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}
