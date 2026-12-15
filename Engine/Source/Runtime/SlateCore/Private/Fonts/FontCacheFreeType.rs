use super::{Glyph, Typeface};
use freetype::{
    Face, Library,
    face::{KerningMode, LoadFlag},
};
use std::{cell::OnceCell, cell::RefCell, collections::HashMap};

type FontFace = Face<&'static [u8]>;

#[derive(Clone, Copy)]
struct Character {
    face: usize,
    index: u32,
    advance: i32,
}

pub(super) struct FFreeTypeCache {
    faces: Vec<FontFace>,
    sizes: [u16; 5],
    characters: HashMap<(char, u16, Typeface), Character>,
    pairs: HashMap<(char, char, u16, Typeface), i32>,
}

thread_local! {
    static CACHE:OnceCell<Result<RefCell<FFreeTypeCache>,String>>=const { OnceCell::new() };
}

impl FFreeTypeCache {
    /// Keep the mutable size and glyph slot of each face on its owning thread.
    pub(super) fn with<T>(
        buffers: &'static [Vec<u8>; 5],
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        CACHE.with(|slot| {
            let cell = slot
                .get_or_init(|| Self::open(buffers).map(RefCell::new))
                .as_ref()
                .map_err(|e| format!("Initialize FreeType cache: {e}"))?;
            let mut cache = cell
                .try_borrow_mut()
                .map_err(|e| format!("Reentrant font lookup: {e}"))?;
            run(&mut cache).map_err(|e| format!("Access font cache: {e}"))
        })
    }

    /// Share immutable font bytes while retaining an independent FreeType library per thread.
    fn open(buffers: &'static [Vec<u8>; 5]) -> Result<Self, String> {
        let library = Library::init().map_err(|e| format!("Initialize FreeType: {e}"))?;
        let mut faces = Vec::with_capacity(buffers.len());
        for (index, bytes) in buffers.iter().enumerate() {
            faces.push(
                library
                    .new_memory_face2(bytes.as_slice(), 0)
                    .map_err(|e| format!("Decode typeface {index}: {e}"))?,
            );
        }
        Ok(Self {
            faces,
            sizes: [0; 5],
            characters: HashMap::new(),
            pairs: HashMap::new(),
        })
    }

    /// Select the primary face before considering the fallback character map.
    fn primary(style: Typeface) -> usize {
        match style {
            Typeface::Regular => 0,
            Typeface::Bold => 1,
            Typeface::Italic => 3,
            Typeface::Mono => 4,
        }
    }

    /// Apply Slate's pixel-size request only when a face changes scale.
    fn select(&mut self, index: usize, px: u16) -> Result<&FontFace, String> {
        let face = &self.faces[index];
        if px == 0 {
            return Err("Invalid zero font size".into());
        }
        if self.sizes[index] != px {
            face.set_pixel_sizes(px.into(), px.into())
                .map_err(|e| format!("Set face {index} to {px}px: {e}"))?;
            self.sizes[index] = px;
        }
        Ok(face)
    }

    /// Convert FreeType signed 26.6 metrics to snapped pixel coordinates.
    fn rounded(value: impl Into<i64>) -> i32 {
        ((value.into() + 32) >> 6) as i32
    }

    /// Compute the primary line height and baseline independently of fallback glyphs.
    pub(super) fn line(&mut self, px: u16, style: Typeface) -> Result<(i32, i32), String> {
        let face = self
            .select(Self::primary(style), px)
            .map_err(|e| format!("Set line size: {e}"))?;
        let m = face.size_metrics().ok_or("Missing FreeType size metrics")?;
        if !face.is_scalable() {
            let height = Self::rounded(m.height);
            return Ok((height, height + Self::rounded(m.descender)));
        }
        // FreeType rounds size metrics outwards. Scale the design units before snapping instead.
        let scaled = |value: i16| {
            let product = i64::from(value) * i64::from(m.y_scale);
            Self::rounded((product + 0x8000 - i64::from(product < 0)) >> 16)
        };
        let height = scaled(face.height());
        Ok((height, height + scaled(face.descender())))
    }

    /// Load scalable outlines using the normal hinting target for the default Slate faces.
    fn load(face: &FontFace, index: u32) -> Result<(), String> {
        let flags = LoadFlag::TARGET_NORMAL | LoadFlag::COLOR;
        let flags = if face.is_scalable() {
            flags | LoadFlag::NO_BITMAP
        } else {
            flags
        };
        face.load_glyph(index, flags)
            .map_err(|e| format!("Load glyph {index}: {e}"))
    }

    /// Cache hinted advances by face request and physical render size.
    fn character(&mut self, ch: char, px: u16, style: Typeface) -> Result<Character, String> {
        let key = (ch, px, style);
        if let Some(item) = self.characters.get(&key) {
            return Ok(*item);
        }
        let primary = Self::primary(style);
        let (face, index) = if let Some(glyph) = self.faces[primary].get_char_index(ch as usize) {
            (primary, glyph)
        } else {
            (2, self.faces[2].get_char_index(ch as usize).unwrap_or(0))
        };
        let selected = self
            .select(face, px)
            .map_err(|e| format!("Size glyph {ch}: {e}"))?;
        Self::load(selected, index).map_err(|e| format!("Measure {ch}: {e}"))?;
        let advance = Self::rounded(selected.glyph().advance().x);
        let item = Character {
            face,
            index,
            advance,
        };
        self.characters.insert(key, item);
        Ok(item)
    }

    /// Kerning is defined only between glyphs of a single face.
    fn kerning(
        &mut self,
        left: char,
        right: char,
        px: u16,
        style: Typeface,
    ) -> Result<i32, String> {
        let key = (left, right, px, style);
        if let Some(&value) = self.pairs.get(&key) {
            return Ok(value);
        }
        let a = self
            .character(left, px, style)
            .map_err(|e| format!("Left glyph: {e}"))?;
        let b = self
            .character(right, px, style)
            .map_err(|e| format!("Right glyph: {e}"))?;
        let value = if a.face == b.face && self.faces[a.face].has_kerning() {
            let face = self
                .select(a.face, px)
                .map_err(|e| format!("Size kerning pair: {e}"))?;
            let shift = face
                .get_kerning(a.index, b.index, KerningMode::KerningDefault)
                .map_err(|e| format!("Kern {left}{right}: {e}"))?;
            Self::rounded(shift.x)
        } else {
            0
        };
        self.pairs.insert(key, value);
        Ok(value)
    }

    /// Return the adjustment before a glyph and its independent advance in physical pixels.
    pub(super) fn step(
        &mut self,
        previous: Option<char>,
        ch: char,
        px: u16,
        style: Typeface,
    ) -> Result<(i32, i32), String> {
        let advance = self
            .character(ch, px, style)
            .map_err(|e| format!("Read advance: {e}"))?
            .advance;
        let kern = match previous {
            Some(left) => self
                .kerning(left, ch, px, style)
                .map_err(|e| format!("Read pair: {e}"))?,
            None => 0,
        };
        Ok((kern, advance))
    }

    /// Copy coverage into a tight top-down mask before the next glyph replaces the slot.
    pub(super) fn rasterize(
        &mut self,
        ch: char,
        px: u16,
        style: Typeface,
    ) -> Result<Glyph, String> {
        let item = self
            .character(ch, px, style)
            .map_err(|e| format!("Resolve glyph: {e}"))?;
        let face = self
            .select(item.face, px)
            .map_err(|e| format!("Set raster size: {e}"))?;
        Self::load(face, item.index).map_err(|e| format!("Raster outline: {e}"))?;
        let slot = face.glyph();
        slot.render_glyph(freetype::RenderMode::Normal)
            .map_err(|e| format!("Render {ch}: {e}"))?;
        let bitmap = slot.bitmap();
        let width = bitmap.width() as usize;
        let height = bitmap.rows() as usize;
        let mut mask = Vec::with_capacity(width * height);
        if width != 0 && height != 0 {
            let pitch = bitmap.pitch().unsigned_abs() as usize;
            let pixels = bitmap.buffer();
            if !matches!(bitmap.pixel_mode(), Ok(freetype::bitmap::PixelMode::Gray))
                || pitch < width
            {
                return Err(format!("Unsupported coverage for {ch}"));
            }
            for y in 0..height {
                let row = if bitmap.pitch() < 0 {
                    height - y - 1
                } else {
                    y
                };
                let start = pitch * row;
                mask.extend_from_slice(pixels.get(start..start + width).ok_or("Short glyph row")?);
            }
        }
        Ok(Glyph {
            width,
            left: slot.bitmap_left(),
            top: slot.bitmap_top(),
            advance: item.advance,
            mask,
        })
    }
}
