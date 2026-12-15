use core_uobject::{package::FPackage, resource::FObjectExport};
use render_assets::texture::UTexture2D;
use ue_core::thumbnail::EThumbnailPayload;

pub struct FLandscapeHeightmap {
    pub size: [usize; 2],
    pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct FLandscapeSample {
    pub height: f32,
    pub normal: [f32; 3],
}

impl FLandscapeSample {
    /// Decode the unsigned elevation and positive-Z hemisphere stored in a BGRA texel.
    pub fn unpack([b, g, r, a]: [u8; 4]) -> Self {
        let height = (f32::from(u16::from_be_bytes([r, g])) - 32768.) / 128.;
        let [x, y] = [b, a].map(|c| f32::from(c) / 127.5 - 1.);
        Self {
            height,
            normal: [x, y, (1. - x * x - y * y).max(0.).sqrt()],
        }
    }

    /// Pack a normalized landscape normal and local height in native channel order.
    pub fn pack(self) -> [u8; 4] {
        let [r, g] = ((self.height * 128. + 32768.).round().clamp(0., 65535.) as u16).to_be_bytes();
        let [x, y, z] = self.normal;
        let length = x.hypot(y).hypot(z);
        let encode = |v: f32| {
            if length > 0. {
                (v / length * 127.5 + 127.5).clamp(0., 255.) as u8
            } else {
                127
            }
        };
        [encode(x), g, r, encode(y)]
    }
}

impl FLandscapeHeightmap {
    /// Read the linear texture source of a landscape height atlas.
    pub(crate) fn read(
        bytes: &[u8],
        package: &FPackage,
        asset: &FObjectExport,
    ) -> Result<Self, String> {
        let (image, srgb) = UTexture2D::export_source(bytes, package, asset)
            .map_err(|e| format!("Heightmap {}: {e}", asset.name))?;
        if srgb || image.encoding != EThumbnailPayload::Bgra8 || image.swap_red_blue {
            return Err(format!("Invalid height encoding {:?}", image.encoding));
        }
        Self::from_source([image.width, image.height], image.compressed)
            .map_err(|e| format!("Height source: {e}"))
    }

    /// Validate the byte count before indexing the top mip.
    pub fn from_source(size: [usize; 2], pixels: Vec<u8>) -> Result<Self, String> {
        if size.contains(&0)
            || size[0].checked_mul(size[1]).and_then(|n| n.checked_mul(4)) != Some(pixels.len())
        {
            return Err(format!(
                "Invalid heightmap {size:?} with {} bytes",
                pixels.len()
            ));
        }
        Ok(Self { size, pixels })
    }
}

pub struct FLandscapeComponentDataInterface<'a> {
    source: &'a FLandscapeHeightmap,
    offset: [usize; 2],
    pub(crate) subsection: usize,
    pub(crate) quads: usize,
}

impl<'a> FLandscapeComponentDataInterface<'a> {
    /// Include each duplicated subsection border in the atlas footprint.
    pub fn new(
        source: &'a FLandscapeHeightmap,
        offset: [usize; 2],
        subsection: usize,
        count: usize,
    ) -> Result<Self, String> {
        if !matches!(count, 1 | 2)
            || !(1..=255).contains(&subsection)
            || !(subsection + 1).is_power_of_two()
        {
            return Err(format!("Invalid landscape layout {count} by {subsection}"));
        }
        let side = (subsection + 1) * count;
        if offset
            .into_iter()
            .zip(source.size)
            .any(|(start, size)| start > size || side > size - start)
        {
            return Err(format!(
                "Tile {offset:?} side {side} outside {:?}",
                source.size
            ));
        }
        Ok(Self {
            source,
            offset,
            subsection,
            quads: subsection * count,
        })
    }

    /// Attribute a shared vertex to the preceding subsection's last texel.
    pub fn texel(&self, x: usize, y: usize) -> Option<[usize; 2]> {
        if x > self.quads || y > self.quads {
            return None;
        }
        let index = |v: usize| v + v.saturating_sub(1) / self.subsection;
        Some([self.offset[0] + index(x), self.offset[1] + index(y)])
    }

    /// Return a grid sample in component-local coordinates.
    pub fn vertex(&self, x: usize, y: usize) -> Option<FLandscapeSample> {
        let [u, v] = self.texel(x, y)?;
        let offset = (v * self.source.size[0] + u) * 4;
        Some(FLandscapeSample::unpack(
            self.source
                .pixels
                .get(offset..offset + 4)?
                .try_into()
                .ok()?,
        ))
    }
}
