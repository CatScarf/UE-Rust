#[path = "LandscapeCollision.rs"]
mod collision;
#[path = "../Public/LandscapeDataAccess.rs"]
mod data;
#[path = "LandscapeRender.rs"]
mod render;
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
pub use data::{FLandscapeComponentDataInterface, FLandscapeHeightmap, FLandscapeSample};
use std::collections::BTreeMap;

pub struct ULandscapeComponent {
    pub export: i32,
    pub section: [i32; 2],
    pub texture: i32,
    pub offset: [usize; 2],
    pub subsection: usize,
    pub count: usize,
}

pub struct ALandscapeProxy {
    pub material: Option<String>,
    pub components: Vec<ULandscapeComponent>,
    section_base: [i32; 2],
    grid: BTreeMap<[i32; 2], usize>,
    textures: BTreeMap<i32, FLandscapeHeightmap>,
}

/// Check package-local references before accessing level exports.
fn export(package: &FPackage, id: i32) -> Result<&FObjectExport, String> {
    usize::try_from(id)
        .ok()
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| package.exports.get(i))
        .ok_or_else(|| format!("Invalid landscape export {id}"))
}

/// Read an integer property with delta-serialized defaults.
fn integer(tags: &[FPropertyTag<'_>], key: &str, default: i32) -> Result<i32, String> {
    let Some(tag) = tags.iter().find(|t| t.name == key) else {
        return Ok(default);
    };
    Ok(i32::from_le_bytes(
        tag.data
            .try_into()
            .map_err(|e| format!("Landscape {key}: {e}"))?,
    ))
}

impl ALandscapeProxy {
    /// Decode component references and share each embedded height atlas across the proxy.
    pub fn read(bytes: &[u8], package: &FPackage, id: i32) -> Result<Self, String> {
        let owner = export(package, id).map_err(|e| format!("Proxy: {e}"))?;
        let fields =
            FPropertyTag::read(bytes, package, owner).map_err(|e| format!("Proxy tags: {e}"))?;
        let material = integer(&fields, "LandscapeMaterial", 0)
            .map_err(|e| format!("Landscape material: {e}"))?;
        let material = package
            .imported_package(material)
            .map_err(|e| format!("Landscape material import: {e}"))?
            .map(str::to_owned);
        let list = fields
            .iter()
            .find(|t| t.name == "LandscapeComponents")
            .ok_or("Missing landscape component array")?;
        let mut reader = ue_core::archive::FArchive::new(list.data);
        let count = reader
            .count("LandscapeComponents")
            .map_err(|e| format!("Landscape size: {e}"))?;
        if count > package.exports.len() || list.data.len() != 4 + 4 * count {
            return Err("Invalid landscape component array".into());
        }
        let mut section_base = [0; 2];
        if let Some(field) = fields
            .iter()
            .find(|t| t.name == "SectionBase" || t.name == "LandscapeSectionOffset")
        {
            let mut ar = ue_core::archive::FArchive::new(field.data);
            for value in &mut section_base {
                *value = ar
                    .i32("SectionBase")
                    .map_err(|e| format!("Landscape offset: {e}"))?
            }
        }
        let mut proxy = Self {
            material,
            section_base,
            grid: BTreeMap::new(),
            components: Vec::with_capacity(count),
            textures: BTreeMap::new(),
        };
        for index in 0..count {
            let component = reader
                .i32("LandscapeComponent")
                .map_err(|e| format!("Landscape component {index}: {e}"))?;
            if component == 0 {
                continue;
            }
            let asset = export(package, component).map_err(|e| format!("Landscape tile: {e}"))?;
            if asset.outer != id || package.object(asset.class) != Ok("LandscapeComponent") {
                return Err(format!("Invalid landscape tile {component}"));
            }
            let tags = FPropertyTag::read(bytes, package, asset)
                .map_err(|e| format!("Landscape tile {component}: {e}"))?;
            let tile = proxy
                .read_component(bytes, package, component, &tags)
                .map_err(|e| format!("Tile {component}: {e}"))?;
            let span = (tile.subsection * tile.count) as i32;
            if proxy
                .components
                .first()
                .is_some_and(|first| first.subsection * first.count != span as usize)
            {
                return Err("Mixed landscape grid sizes".into());
            }
            let key = tile.section.map(|v| v.div_euclid(span));
            if proxy.grid.insert(key, proxy.components.len()).is_some() {
                return Err(format!("Overlapping landscape tile {key:?}"));
            }
            proxy.components.push(tile);
        }
        Ok(proxy)
    }

    /// Resolve scale and bias against the source dimensions before building the grid.
    fn read_component(
        &mut self,
        bytes: &[u8],
        package: &FPackage,
        id: i32,
        tags: &[FPropertyTag<'_>],
    ) -> Result<ULandscapeComponent, String> {
        let texture = integer(tags, "HeightmapTexture", 0)
            .map_err(|e| format!("Heightmap reference: {e}"))?;
        let source = match self.textures.entry(texture) {
            std::collections::btree_map::Entry::Occupied(v) => v.into_mut(),
            std::collections::btree_map::Entry::Vacant(v) => {
                let asset = export(package, texture).map_err(|e| format!("Atlas export: {e}"))?;
                v.insert(
                    FLandscapeHeightmap::read(bytes, package, asset)
                        .map_err(|e| format!("Atlas {texture}: {e}"))?,
                )
            }
        };
        let bias = tags
            .iter()
            .find(|t| t.name == "HeightmapScaleBias")
            .ok_or("Missing atlas scale and bias")?;
        let transform = match bias.data.len() {
            32 => bias
                .data
                .as_chunks::<8>()
                .0
                .iter()
                .map(|&v| f64::from_le_bytes(v))
                .collect::<Vec<_>>(),
            16 => bias
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&v| f64::from(f32::from_le_bytes(v)))
                .collect(),
            n => return Err(format!("Invalid atlas transform size {n}")),
        };
        let mut offset = [0; 2];
        for (axis, value) in offset.iter_mut().enumerate() {
            let dim = source.size[axis] as f64;
            let start = transform[axis + 2] * dim;
            if !start.is_finite()
                || start < 0.
                || !(0.9999..=1.0001).contains(&(dim * transform[axis]))
            {
                return Err("Invalid atlas coordinates".into());
            }
            *value = start.round() as usize;
        }
        let subsection = integer(tags, "SubsectionSizeQuads", 0)
            .map_err(|e| format!("Subsection: {e}"))? as usize;
        let count = integer(tags, "NumSubsections", 0)
            .map_err(|e| format!("Subsection count: {e}"))? as usize;
        let data = FLandscapeComponentDataInterface::new(source, offset, subsection, count)
            .map_err(|e| format!("Grid: {e}"))?;
        if integer(tags, "ComponentSizeQuads", 0).map_err(|e| format!("Component grid: {e}"))?
            as usize
            != data.quads
        {
            return Err("Inconsistent tile size".into());
        }
        let section = [
            integer(tags, "SectionBaseX", 0).map_err(|e| format!("Tile X: {e}"))?,
            integer(tags, "SectionBaseY", 0).map_err(|e| format!("Tile Y: {e}"))?,
        ];
        Ok(ULandscapeComponent {
            export: id,
            section,
            texture,
            offset,
            subsection,
            count,
        })
    }

    /// Borrow the height data at the component's original mip and subsection coordinates.
    pub fn data(
        &self,
        tile: &ULandscapeComponent,
    ) -> Result<FLandscapeComponentDataInterface<'_>, String> {
        let atlas = self
            .textures
            .get(&tile.texture)
            .ok_or("Missing landscape atlas")?;
        FLandscapeComponentDataInterface::new(atlas, tile.offset, tile.subsection, tile.count)
            .map_err(|e| format!("Landscape tile {}: {e}", tile.export))
    }
}
