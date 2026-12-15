use crate::font::{FFontCharacter, UFont};
use crate::level::ULevel;
use crate::material_compiler::FMaterialCompiler;
use crate::material_input::{FMaterialInputs, FMaterialResource};
use crate::mesh::FMeshDescription;
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};
use ue_core::{archive::FArchive, internationalization::FText, transform::FTransform};

#[derive(Clone, Copy)]
enum EHorizontal {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy)]
enum EVertical {
    QuadTop,
    Top,
    Center,
    Bottom,
}

#[derive(Default, Clone)]
pub(crate) struct FTextProperties {
    pub text: Option<String>,
    visible: Option<bool>,
    horizontal: Option<EHorizontal>,
    vertical: Option<EVertical>,
    font: Option<String>,
    material: Option<String>,
    color: Option<[u8; 4]>,
    world_size: Option<f32>,
    x_scale: Option<f32>,
    y_scale: Option<f32>,
    horiz_spacing: Option<f32>,
    vert_spacing: Option<f32>,
}

impl FTextProperties {
    /// Read only serialized overrides so construction templates can supply omitted defaults.
    pub(crate) fn read(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut result = Self::default();
        for field in tags {
            let label = || {
                package
                    .names
                    .resolve(&mut FArchive::new(field.data))
                    .map_err(|e| format!("{} enum: {e}", field.name))
            };
            let number = || -> Result<f32, String> {
                let bytes = field
                    .data
                    .try_into()
                    .map_err(|e| format!("{} float: {e}", field.name))?;
                let value = f32::from_le_bytes(bytes);
                if !value.is_finite() {
                    return Err(format!("Nonfinite {}", field.name));
                }
                Ok(value)
            };
            let asset = || -> Result<Option<String>, String> {
                let index = field
                    .object_index()
                    .map_err(|e| format!("{} reference: {e}", field.name))?;
                if index == 0 {
                    return Ok(None);
                }
                package
                    .imported_package(index)
                    .map(|p| p.map(str::to_owned))
                    .map_err(|e| format!("{} package: {e}", field.name))
            };
            match field.name.as_str() {
                "Text"
                    if package.summary.editor_version() < 32
                        && matches!(field.data, [_, _, _, _, 255]) =>
                {
                    result.text = Some(String::new());
                }
                "Text" => {
                    result.text = Some(
                        FText::deserialize_with_notes(
                            field.data,
                            package.summary.fortnite_main.is_some_and(|v| v >= 260)
                                && package.summary.flags & 0x8000_0000 == 0,
                        )
                        .map_err(|e| format!("Label: {e}"))?,
                    )
                }
                "bVisible" => result.visible = Some(field.flags & 16 != 0),
                "HorizontalAlignment" => {
                    result.horizontal = Some(match label()?.as_str() {
                        "EHTA_Left" => EHorizontal::Left,
                        "EHTA_Center" => EHorizontal::Center,
                        "EHTA_Right" => EHorizontal::Right,
                        value => return Err(format!("Unknown horizontal alignment {value}")),
                    })
                }
                "VerticalAlignment" => {
                    result.vertical = Some(match label()?.as_str() {
                        "EVRTA_QuadTop" => EVertical::QuadTop,
                        "EVRTA_TextCenter" => EVertical::Center,
                        "EVRTA_TextTop" => EVertical::Top,
                        "EVRTA_TextBottom" => EVertical::Bottom,
                        value => return Err(format!("Unknown vertical alignment {value}")),
                    })
                }
                "WorldSize" => result.world_size = Some(number()?),
                "XScale" => result.x_scale = Some(number()?),
                "YScale" => result.y_scale = Some(number()?),
                "HorizSpacingAdjust" => result.horiz_spacing = Some(number()?),
                "VertSpacingAdjust" => result.vert_spacing = Some(number()?),
                "TextRenderColor" => {
                    result.color = Some(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Text BGRA: {e}"))?,
                    )
                }
                "Font" => result.font = asset()?,
                "TextMaterial" => result.material = asset()?,
                _ => {}
            }
        }
        Ok(result)
    }

    /// Fill missing instance fields from the nearest inherited archetype.
    pub(crate) fn inherit(&mut self, other: &Self) {
        self.text = self.text.take().or_else(|| other.text.clone());
        self.font = self.font.take().or_else(|| other.font.clone());
        self.material = self.material.take().or_else(|| other.material.clone());
        self.visible = self.visible.or(other.visible);
        self.color = self.color.or(other.color);
        self.horizontal = self.horizontal.or(other.horizontal);
        self.vertical = self.vertical.or(other.vertical);
        self.world_size = self.world_size.or(other.world_size);
        self.x_scale = self.x_scale.or(other.x_scale);
        self.y_scale = self.y_scale.or(other.y_scale);
        self.horiz_spacing = self.horiz_spacing.or(other.horiz_spacing);
        self.vert_spacing = self.vert_spacing.or(other.vert_spacing);
    }
}

pub struct UTextRenderComponent {
    pub name: String,
    pub blueprint: Option<String>,
    pub relative: FTransform,
    pub(crate) properties: FTextProperties,
}

impl UTextRenderComponent {
    /// Resolve the owning Blueprint and transform the attachment chain into actor space.
    pub(crate) fn read(
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
        is_root: bool,
        root: i32,
        actor: FTransform,
    ) -> Result<Self, String> {
        let tags =
            FPropertyTag::read(bytes, package, item).map_err(|e| format!("Text fields: {e}"))?;
        let properties =
            FTextProperties::read(package, &tags).map_err(|e| format!("Text properties: {e}"))?;
        let owner = ULevel::export(package, item.outer).map_err(|e| format!("Text owner: {e}"))?;
        let blueprint = if owner.class < 0
            && package
                .object(owner.class)
                .map_err(|e| format!("Text class: {e}"))?
                .ends_with("_C")
        {
            package
                .imported_package(owner.class)
                .map_err(|e| format!("Text class package: {e}"))?
                .map(str::to_owned)
        } else {
            None
        };
        let relative = if is_root {
            FTransform::identity()
        } else {
            crate::instanced_static_mesh::FLevelMeshComponent::attachment(
                bytes, package, item, root, actor, &tags,
            )
            .map_err(|e| format!("Text transform: {e}"))?
        };
        Ok(Self {
            name: item.name.clone(),
            blueprint,
            relative,
            properties,
        })
    }

    /// Expose the instance text before inherited defaults are applied.
    pub fn text(&self) -> Option<&str> {
        self.properties.text.as_deref()
    }
}

struct FLine<'a> {
    glyphs: Vec<(f32, &'a FFontCharacter)>,
    width: f32,
    height: f32,
}

impl<'a> FLine<'a> {
    /// Compute pen positions once for both horizontal alignment and mesh generation.
    fn measure(font: &'a UFont, text: &str, scale: [f32; 2], spacing: [f32; 2]) -> Self {
        let mut line = Self {
            glyphs: Vec::new(),
            width: 0.,
            height: 0.,
        };
        let mut pen = 0.;
        let mut codes = text.encode_utf16().peekable();
        while let Some(code) = codes.next() {
            let Some(g) = font.glyph(code) else {
                continue;
            };
            if !g.size.contains(&0) {
                line.glyphs.push((pen, g));
            }
            pen += g.size[0] as f32 * scale[0];
            line.width = line.width.max(pen);
            line.height = line
                .height
                .max((g.vertical_offset as f32 + g.size[1] as f32 + spacing[1]) * scale[1]);
            if codes
                .peek()
                .is_some_and(|&next| !char::from_u32(next.into()).is_some_and(char::is_whitespace))
            {
                pen += (font.kerning as f32 + spacing[0]) * scale[0];
            }
        }
        line
    }
}

impl FTextProperties {
    /// Lay out offline glyphs in the local negative Y and negative Z text plane.
    fn layout(&self, font: &UFont, text: &str) -> BTreeMap<usize, FMeshDescription> {
        let height = font.max_height as f32;
        let size = self.world_size.unwrap_or(height) / height;
        let scale = [
            self.x_scale.unwrap_or(1.) * size,
            self.y_scale.unwrap_or(1.) * size,
        ];
        let spacing = [
            self.horiz_spacing.unwrap_or(0.),
            self.vert_spacing.unwrap_or(0.),
        ];
        let normalized = text.replace("<br>", "\n").replace("\r\n", "\n");
        let lines: Vec<_> = normalized
            .split_terminator('\n')
            .map(|s| FLine::measure(font, s, scale, spacing))
            .collect();
        let advance = |line: &FLine<'_>| {
            if line.height > 0. {
                line.height
            } else {
                height
            }
        };
        let total: f32 = lines.iter().map(advance).sum();
        let mut y = match self.vertical.unwrap_or(EVertical::Bottom) {
            EVertical::Top => 0.,
            EVertical::Bottom => -total,
            EVertical::Center => -total * 0.5,
            EVertical::QuadTop => lines.first().map_or(0., |l| l.height),
        };
        let mut meshes = BTreeMap::new();
        for line in lines {
            let x = match self.horizontal.unwrap_or(EHorizontal::Left) {
                EHorizontal::Left => 0.,
                EHorizontal::Center => -line.width * 0.5,
                EHorizontal::Right => -line.width,
            };
            for &(pen, g) in &line.glyphs {
                let mesh = meshes
                    .entry(g.page)
                    .or_insert_with(FMeshDescription::default);
                Self::quad(mesh, g, font.pages[g.page].extent, [x + pen, y], scale);
            }
            y += advance(&line);
        }
        meshes
    }

    /// Emit two indexed faces with the atlas UVs and text tangent basis.
    fn quad(
        mesh: &mut FMeshDescription,
        g: &FFontCharacter,
        extent: [usize; 2],
        [left, y]: [f32; 2],
        [sx, sy]: [f32; 2],
    ) {
        let base = mesh.positions.len();
        let right = left + g.size[0] as f32 * sx;
        let top = y + g.vertical_offset as f32 * sy;
        let bottom = top + g.size[1] as f32 * sy;
        mesh.positions.extend([
            [0., -left, -top],
            [0., -right, -top],
            [0., -left, -bottom],
            [0., -right, -bottom],
        ]);
        let [u, v] = [0, 1].map(|i| g.start[i] as f32 / extent[i] as f32);
        let [s, t] = [0, 1].map(|i| (g.start[i] + g.size[i]) as f32 / extent[i] as f32);
        let uv = [[u, v], [s, v], [u, t], [s, t]];
        for face in [[0, 3, 1], [0, 2, 3]] {
            mesh.triangles.push(face.map(|i| base + i));
            mesh.uv0.push(face.map(|i| uv[i]));
            mesh.normals.push([[1., 0., 0.]; 3]);
            mesh.tangents.push([[0., -1., 0., 1.]; 3]);
            mesh.polygon_groups.push(0);
        }
    }
}

pub(crate) struct FTextLayout {
    pub properties: FTextProperties,
    font: Arc<UFont>,
    pub page: usize,
}

impl FTextLayout {
    /// Reuse the originating font atlas and paragraph style when a component changes its text.
    pub(crate) fn geometry(&self, text: &str) -> FMeshDescription {
        self.properties
            .layout(&self.font, text)
            .remove(&self.page)
            .unwrap_or_default()
    }
}

pub(crate) struct FTextBatch {
    pub layout: FTextLayout,
    pub mesh: FMeshDescription,
    pub path: String,
    pub resource: FMaterialResource,
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct FTextBinding {
    font: String,
    page: usize,
    material: String,
    color: [u8; 4],
}

#[derive(Default)]
pub(crate) struct FTextRenderSceneProxy {
    fonts: BTreeMap<String, Arc<UFont>>,
    graphs: BTreeMap<String, (Vec<u8>, FPackage)>,
    resources: BTreeMap<FTextBinding, FMaterialResource>,
}

impl FTextRenderSceneProxy {
    /// Load each referenced font and material package once for this scene.
    fn load(
        path: &str,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Vec<u8>, String> {
        let file = resolve(path)
            .map_err(|e| format!("Resolve {path}: {e}"))?
            .ok_or_else(|| format!("Missing {path}"))?;
        std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))
    }

    /// Compile the original material for each distinct page and vertex tint.
    pub(crate) fn build(
        &mut self,
        properties: &FTextProperties,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Vec<FTextBatch>, String> {
        let text = properties.text.as_deref().unwrap_or("Text");
        if properties.visible == Some(false) {
            return Ok(Vec::new());
        }
        let font_path = properties
            .font
            .as_deref()
            .unwrap_or("/Engine/EngineFonts/RobotoDistanceField");
        let path = properties
            .material
            .as_deref()
            .unwrap_or("/Engine/EngineMaterials/DefaultTextMaterialOpaque");
        if !self.fonts.contains_key(font_path) {
            let bytes = Self::load(font_path, resolve).map_err(|e| format!("Load font: {e}"))?;
            let font = UFont::read(&bytes).map_err(|e| format!("Font {font_path}: {e}"))?;
            self.fonts.insert(font_path.to_owned(), Arc::new(font));
        }
        let font = self.fonts.get(font_path).ok_or("Missing cached font")?;
        if !self.graphs.contains_key(path) {
            let bytes = Self::load(path, resolve).map_err(|e| format!("Load text graph: {e}"))?;
            let package = FPackage::read(&bytes).map_err(|e| format!("Material {path}: {e}"))?;
            self.graphs.insert(path.into(), (bytes, package));
        }
        let (bytes, package) = self.graphs.get(path).ok_or("Missing text graph")?;
        let mut batches = Vec::new();
        let mut pages = properties.layout(font, text);
        for page in 0..font.pages.len() {
            let mut mesh = pages.remove(&page).unwrap_or_default();
            let color = properties.color.unwrap_or([255; 4]);
            let key = FTextBinding {
                font: font_path.to_owned(),
                page,
                material: path.to_owned(),
                color,
            };
            let resource = match self.resources.entry(key) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let source = font.pages[page].source.clone();
                    let program = FMaterialCompiler::compile_text(
                        bytes, package, resolve, font_path, source, color,
                    )
                    .map_err(|e| format!("Compile {path}: {e}"))?;
                    let [r, g, b, _] = ue_core::color::FLinearColor::from_bgra(color).0;
                    let inputs = FMaterialInputs {
                        base_color: [r, g, b],
                        metallic: program.metallic,
                        specular: program.specular,
                        roughness: program.roughness,
                    };
                    e.insert(FMaterialResource {
                        two_sided: {
                            let asset = package
                                .exports
                                .iter()
                                .find(|export| export.asset)
                                .ok_or_else(|| format!("Missing text material export in {path}"))?;
                            let flags = FPropertyTag::read(bytes, package, asset)
                                .map_err(|e| format!("Read text material flags for {path}: {e}"))?;
                            FMaterialResource::is_two_sided(&flags, &[])
                        },
                        sky_terms: 0,
                        inputs,
                        program: Some(Arc::new(program)),
                    })
                }
            };
            mesh.materials.push(path.into());
            batches.push(FTextBatch {
                layout: FTextLayout {
                    properties: properties.clone(),
                    font: font.clone(),
                    page,
                },
                mesh,
                path: path.into(),
                resource: resource.clone(),
            });
        }
        Ok(batches)
    }
}
