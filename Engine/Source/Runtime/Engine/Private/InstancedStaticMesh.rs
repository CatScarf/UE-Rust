use crate::{component::UStaticMeshComponent, level::ULevel};
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

pub use procedural_mesh_component::{
    EProcMeshSliceCapOption, FProcMeshSlice, FProcMeshStreams, UKismetProceduralMeshLibrary,
    UProceduralMeshComponent,
};

pub(crate) struct FPaperReadContext<'a> {
    pub bytes: &'a [u8],
    pub package: &'a FPackage,
    pub index: i32,
    pub root: i32,
    pub actor: FTransform,
    pub asset_paths: &'a BTreeMap<&'a str, &'a Path>,
}

pub(crate) struct FPaperAttachment {
    pub mesh: FLevelMeshComponent,
    pub baked_texture: Option<String>,
    pub additional_textures: Vec<Option<String>>,
}

struct FPaperSource {
    sprite: Option<String>,
    collision: Option<String>,
    color: [f32; 4],
    overrides: Vec<Option<String>>,
}

pub struct FLevelMeshComponent {
    pub primitive: crate::primitive_component::UPrimitiveComponent,
    pub procedural: Option<UProceduralMeshComponent>,
    pub(crate) hulls: std::sync::Arc<Vec<crate::convex::FKConvexElem>>,
    pub name: String,
    pub(crate) export: i32,
    pub(crate) instanced: bool,
    pub(crate) spline: Option<Box<crate::spline_mesh_component::USplineMeshComponent>>,
    pub(crate) body: crate::body_instance::FBodyInstance,
    pub blueprint: Option<String>,
    pub mesh: Option<String>,
    pub overrides: Option<Vec<Option<String>>>,
    pub instances: Vec<FTransform>,
    pub custom_data: Vec<f32>,
}

impl FLevelMeshComponent {
    /// Collect the component attachment chain and instance matrices in actor space.
    pub(crate) fn read(
        bytes: &[u8],
        package: &FPackage,
        index: i32,
        root: i32,
        actor: FTransform,
        poses: &crate::light_component::FTemplatePoses,
    ) -> Result<Option<Self>, String> {
        let item = ULevel::export(package, index).map_err(|e| format!("Mesh export: {e}"))?;
        let fields =
            FPropertyTag::read(bytes, package, item).map_err(|e| format!("Component tags: {e}"))?;
        if fields
            .iter()
            .any(|f| f.name == "bVisible" && f.flags & 16 == 0)
        {
            return Ok(None);
        }
        let owner =
            ULevel::export(package, item.outer).map_err(|e| format!("Component owner: {e}"))?;
        let class = package
            .object(item.class)
            .map_err(|e| format!("Mesh component class: {e}"))?;
        let relative = if index == root {
            FTransform::identity()
        } else {
            let pose =
                crate::light_component::FTemplatePose::resolve(&fields, poses.get(&item.name))
                    .map_err(|e| format!("Placed mesh {}: {e}", item.name))?;
            Self::attachment_with_pose(bytes, package, item, root, actor, &fields, (pose, poses))
                .map_err(|e| format!("Component attachment: {e}"))?
        };
        let (instances, custom_data) = if class == "InstancedStaticMeshComponent" {
            let data = UInstancedStaticMeshComponent::read(bytes, package, item)
                .map_err(|e| format!("Instance data: {e}"))?;
            let instances = data
                .transforms
                .into_iter()
                .map(|t| relative.child(t, [false; 3]))
                .collect();
            (instances, data.custom_data)
        } else {
            (vec![relative], Vec::new())
        };
        if instances.is_empty() {
            return Ok(None);
        }
        let override_tag = fields.iter().any(|f| f.name == "OverrideMaterials");
        let overrides = if override_tag {
            Some(
                UStaticMeshComponent::overrides(bytes, package, &fields)
                    .map_err(|e| format!("Materials: {e}"))?,
            )
        } else {
            None
        };
        let reference =
            ULevel::reference(&fields, "StaticMesh").map_err(|e| format!("Mesh reference: {e}"))?;
        if reference == 0 && fields.iter().any(|f| f.name == "StaticMesh") {
            return Ok(None);
        }
        let mesh = package
            .imported_package(reference)
            .map_err(|e| format!("Mesh asset: {e}"))?
            .map(str::to_owned);
        let blueprint = if owner.class < 0
            && package
                .object(owner.class)
                .map_err(|e| format!("Owner class: {e}"))?
                .ends_with("_C")
        {
            package
                .imported_package(owner.class)
                .map_err(|e| format!("Owner blueprint: {e}"))?
                .map(str::to_owned)
        } else {
            None
        };
        let procedural = if class == "ProceduralMeshComponent" {
            let component = UProceduralMeshComponent::read(package, &fields)
                .map_err(|e| format!("Read {} sections: {e}", item.name))?;
            if component.sections().is_empty() {
                return Ok(None);
            }
            Some(component)
        } else {
            None
        };
        if mesh.is_none() && blueprint.is_none() && procedural.is_none() {
            return Ok(None);
        }
        Ok(Some(Self {
            name: item.name.clone(),
            primitive: crate::primitive_component::UPrimitiveComponent::from_mesh_fields(
                package, &fields,
            )
            .map_err(|e| format!("Read attached mesh lighting on {}: {e}", item.name))?,
            hulls: if procedural.is_some() {
                std::sync::Arc::new(
                    crate::body::UBodySetup::procedural(bytes, package, index, &fields)
                        .map_err(|e| format!("Procedural collision {index}: {e}"))?,
                )
            } else {
                Default::default()
            },
            procedural,
            export: index,
            instanced: class == "InstancedStaticMeshComponent",
            spline: if class == "SplineMeshComponent" {
                Some(Box::new(
                    crate::spline_mesh_component::USplineMeshComponent::read(package, &fields)
                        .map_err(|e| format!("Spline instance: {e}"))?,
                ))
            } else {
                None
            },
            body: crate::body_instance::FBodyInstance::read(package, &fields)
                .map_err(|e| format!("Mesh collision: {e}"))?,
            blueprint,
            mesh,
            overrides,
            instances,
            custom_data,
        }))
    }

    /// Resolve owner Blueprint package name when an actor descends from a generated class.
    fn owner_blueprint(
        package: &FPackage,
        owner: &FObjectExport,
    ) -> Result<Option<String>, String> {
        if owner.class < 0
            && package
                .object(owner.class)
                .map_err(|e| format!("Owner class: {e}"))?
                .ends_with("_C")
        {
            package
                .imported_package(owner.class)
                .map_err(|e| format!("Owner blueprint: {e}"))
                .map(|p| p.map(str::to_owned))
        } else {
            Ok(None)
        }
    }

    /// Decode a Paper2D sprite or flipbook component and its sprite texture overrides.
    pub(crate) fn read_paper(
        ctx: &FPaperReadContext<'_>,
        poses: &crate::light_component::FTemplatePoses,
        defaults: &crate::light_component::FPaperDefaults,
    ) -> Result<Option<FPaperAttachment>, String> {
        let item =
            ULevel::export(ctx.package, ctx.index).map_err(|e| format!("Paper export: {e}"))?;
        let fields = FPropertyTag::read(ctx.bytes, ctx.package, item)
            .map_err(|e| format!("Paper tags: {e}"))?;
        let Some(relative) = Self::paper_pose(ctx, item, &fields, poses)? else {
            return Ok(None);
        };
        let class = ctx
            .package
            .object(item.class)
            .map_err(|e| format!("Paper component class: {e}"))?;
        let source = Self::resolve_paper_source(ctx, class, &fields, defaults)?;
        let Some(sprite_path) = source.sprite else {
            return Ok(None);
        };
        let Some(&file) = ctx.asset_paths.get(sprite_path.as_str()) else {
            return Ok(None);
        };
        let sprite_bytes =
            std::fs::read(file).map_err(|e| format!("Read sprite {sprite_path}: {e}"))?;
        let sprite_pkg = FPackage::read(&sprite_bytes)
            .map_err(|e| format!("Sprite package {sprite_path}: {e}"))?;
        let sprite = paper2d::UPaperSprite::read(&sprite_bytes)
            .map_err(|e| format!("Sprite {sprite_path}: {e}"))?;
        let procedural = paper2d::UPaperSpriteComponent::to_procedural_mesh(&sprite, source.color)
            .map_err(|e| format!("Sprite mesh {}: {e}", item.name))?;
        if procedural.sections().is_empty() {
            return Ok(None);
        }
        let hulls = Self::read_paper_collision(
            &sprite_path,
            &sprite_bytes,
            &sprite_pkg,
            sprite.body_setup_export,
            source.collision.as_deref(),
            ctx.asset_paths,
        )?;
        let mats = paper2d::UPaperSpriteComponent::resolve_materials(&sprite, &source.overrides)
            .into_iter()
            .map(Some)
            .collect();
        Ok(Some(FPaperAttachment {
            mesh: Self::build_paper_attachment(
                ctx, item, &fields, procedural, hulls, mats, relative,
            )?,
            baked_texture: sprite.baked_source_texture,
            additional_textures: sprite.additional_source_textures,
        }))
    }

    /// Resolve visibility and actor-relative transform for a Paper2D component.
    fn paper_pose(
        ctx: &FPaperReadContext<'_>,
        item: &FObjectExport,
        fields: &[FPropertyTag<'_>],
        poses: &crate::light_component::FTemplatePoses,
    ) -> Result<Option<FTransform>, String> {
        let base_pose = poses.get(&item.name);
        let visible = fields
            .iter()
            .find(|f| f.name == "bVisible")
            .map(|f| f.flags & 16 != 0)
            .or_else(|| base_pose.and_then(|p| p.visible));
        if visible == Some(false) {
            return Ok(None);
        }
        if ctx.index == ctx.root {
            return Ok(Some(FTransform::identity()));
        }
        let pose = crate::light_component::FTemplatePose::resolve(fields, base_pose)
            .map_err(|e| format!("Paper pose {}: {e}", item.name))?;
        Self::attachment_with_pose(
            ctx.bytes,
            ctx.package,
            item,
            ctx.root,
            ctx.actor,
            fields,
            (pose, poses),
        )
        .map(Some)
        .map_err(|e| format!("Paper attachment: {e}"))
    }

    /// Assemble FLevelMeshComponent wrapper around a decoded Paper2D sprite proxy.
    fn build_paper_attachment(
        ctx: &FPaperReadContext<'_>,
        item: &FObjectExport,
        fields: &[FPropertyTag<'_>],
        procedural: UProceduralMeshComponent,
        hulls: Vec<crate::convex::FKConvexElem>,
        mats: Vec<Option<String>>,
        relative: FTransform,
    ) -> Result<Self, String> {
        let owner =
            ULevel::export(ctx.package, item.outer).map_err(|e| format!("Paper owner: {e}"))?;
        Ok(Self {
            name: item.name.clone(),
            primitive: crate::primitive_component::UPrimitiveComponent::from_mesh_fields(
                ctx.package,
                fields,
            )
            .map_err(|e| format!("Paper lighting {}: {e}", item.name))?,
            procedural: Some(procedural),
            hulls: std::sync::Arc::new(hulls),
            export: ctx.index,
            instanced: false,
            spline: None,
            body: crate::body_instance::FBodyInstance::read(ctx.package, fields)
                .map_err(|e| format!("Paper collision: {e}"))?,
            blueprint: Self::owner_blueprint(ctx.package, owner)?,
            mesh: None,
            overrides: Some(mats),
            instances: vec![relative],
            custom_data: Vec::new(),
        })
    }

    /// Resolve active sprite package, collision sprite package, color, and material overrides.
    fn resolve_paper_source(
        ctx: &FPaperReadContext<'_>,
        class: &str,
        fields: &[FPropertyTag<'_>],
        defaults: &crate::light_component::FPaperDefaults,
    ) -> Result<FPaperSource, String> {
        let has_color = fields.iter().any(|t| t.name == "SpriteColor");
        let overrides = if fields.iter().any(|t| t.name == "OverrideMaterials") {
            UStaticMeshComponent::overrides(ctx.bytes, ctx.package, fields)
                .map_err(|e| format!("Paper overrides: {e}"))?
        } else {
            defaults.overrides.clone().unwrap_or_default()
        };
        if class == "PaperFlipbookComponent" {
            return Self::resolve_flipbook_source(ctx, fields, defaults, has_color, overrides);
        }
        let mut comp = paper2d::UPaperSpriteComponent::read_tags(ctx.package, fields)?;
        if !has_color && let Some(c) = defaults.sprite_color {
            comp.sprite_color = c;
        }
        let sprite = comp
            .source_sprite
            .or_else(|| defaults.source_sprite.clone());
        Ok(FPaperSource {
            collision: sprite.clone(),
            sprite,
            color: comp.sprite_color,
            overrides,
        })
    }

    /// Resolve rendered and collision sprites from a UPaperFlipbookComponent property stream.
    fn resolve_flipbook_source(
        ctx: &FPaperReadContext<'_>,
        fields: &[FPropertyTag<'_>],
        defaults: &crate::light_component::FPaperDefaults,
        has_color: bool,
        overrides: Vec<Option<String>>,
    ) -> Result<FPaperSource, String> {
        let mut comp = paper2d::UPaperFlipbookComponent::read_tags(ctx.package, fields)?;
        if !has_color && let Some(c) = defaults.sprite_color {
            comp.sprite_color = c;
        }
        let color = comp.sprite_color;
        let flip_path = comp
            .source_flipbook
            .clone()
            .or_else(|| defaults.source_flipbook.clone());
        let Some(file) = flip_path
            .as_deref()
            .and_then(|path| ctx.asset_paths.get(path))
            .copied()
        else {
            return Ok(FPaperSource {
                sprite: None,
                collision: None,
                color,
                overrides,
            });
        };
        let bytes =
            std::fs::read(file).map_err(|e| format!("Read flipbook {}: {e}", file.display()))?;
        let flipbook = paper2d::UPaperFlipbook::read(&bytes)
            .map_err(|e| format!("Flipbook {}: {e}", file.display()))?;
        Ok(FPaperSource {
            sprite: comp.active_sprite(&flipbook).map(str::to_owned),
            collision: comp.collision_sprite(&flipbook).map(str::to_owned),
            color,
            overrides,
        })
    }
    /// Extract convex hulls from either the rendered sprite or flipbook collision sprite.
    fn read_paper_collision(
        sprite_path: &str,
        sprite_bytes: &[u8],
        sprite_pkg: &FPackage,
        sprite_body_export: i32,
        collision_path: Option<&str>,
        asset_paths: &BTreeMap<&str, &Path>,
    ) -> Result<Vec<crate::convex::FKConvexElem>, String> {
        let Some(target_path) = collision_path else {
            return Ok(Vec::new());
        };
        if target_path == sprite_path {
            return crate::body::UBodySetup::from_export(
                sprite_bytes,
                sprite_pkg,
                sprite_body_export,
            );
        }
        let Some(&file) = asset_paths.get(target_path) else {
            return Ok(Vec::new());
        };
        let bytes =
            std::fs::read(file).map_err(|e| format!("Read collision {target_path}: {e}"))?;
        let pkg =
            FPackage::read(&bytes).map_err(|e| format!("Collision package {target_path}: {e}"))?;
        let sprite = paper2d::UPaperSprite::read(&bytes)
            .map_err(|e| format!("Collision sprite {target_path}: {e}"))?;
        crate::body::UBodySetup::from_export(&bytes, &pkg, sprite.body_setup_export)
    }

    /// Apply parent component transforms from the actor root down to this mesh.
    pub(crate) fn attachment(
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
        root: i32,
        actor: FTransform,
        fields: &[FPropertyTag<'_>],
    ) -> Result<FTransform, String> {
        let pose = ULevel::transform(fields).map_err(|e| format!("Relative pose: {e}"))?;
        Self::attachment_with_pose(
            bytes,
            package,
            item,
            root,
            actor,
            fields,
            (pose, &Default::default()),
        )
        .map_err(|e| format!("Mesh parent chain: {e}"))
    }

    /// Walk parent attachments starting with a pose resolved from a component template.
    pub(crate) fn attachment_with_pose(
        bytes: &[u8],
        package: &FPackage,
        item: &FObjectExport,
        root: i32,
        actor: FTransform,
        fields: &[FPropertyTag<'_>],
        (pose, poses): crate::light_component::FAttachmentPose<'_>,
    ) -> Result<FTransform, String> {
        let mut chain = vec![pose];
        let mut parent =
            ULevel::reference(fields, "AttachParent").map_err(|e| format!("Parent: {e}"))?;
        let mut seen = BTreeSet::new();
        while parent != 0 && parent != root {
            if !seen.insert(parent) {
                return Err(format!("Attachment cycle at {parent}"));
            }
            let export =
                ULevel::export(package, parent).map_err(|e| format!("Parent export: {e}"))?;
            if export.outer != item.outer {
                return Err(format!("Foreign component {}", export.name));
            }
            let tags = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Parent fields: {e}"))?;
            chain.push(
                crate::light_component::FTemplatePose::resolve(&tags, poses.get(&export.name))
                    .map_err(|e| format!("Parent pose: {e}"))?,
            );
            parent =
                ULevel::reference(&tags, "AttachParent").map_err(|e| format!("Ancestor: {e}"))?;
        }
        let mut pose = actor;
        for (relative, absolute) in chain.into_iter().rev() {
            pose = pose.child(relative, absolute);
        }
        Ok(pose.relative_to(actor))
    }
}

pub struct UInstancedStaticMeshComponent {
    pub transforms: Vec<FTransform>,
    pub custom_data: Vec<f32>,
}

impl UInstancedStaticMeshComponent {
    /// Read uncooked static mesh LOD lighting identifiers before the instance payload.
    fn skip_lods(ar: &mut FArchive<'_>) -> Result<(), String> {
        let modified = ar
            .count("UCSModifiedProperties")
            .map_err(|e| format!("Construction script properties: {e}"))?;
        if modified != 0 {
            return Err(format!("Unsupported {modified} UCS property records"));
        }
        let levels = ar.count("LODData").map_err(|e| format!("LOD count: {e}"))?;
        for level in 0..levels {
            let strip = ar
                .take(2)
                .map_err(|e| format!("LOD {level} strip flags: {e}"))?;
            if strip[0] & 2 == 0 {
                ar.guid()
                    .map_err(|e| format!("LOD {level} build identifier: {e}"))?;
            }
            if strip[1] & 1 == 0
                && ar
                    .take(1)
                    .map_err(|e| format!("LOD {level} color flag: {e}"))?[0]
                    != 0
            {
                return Err(format!("LOD {level} contains vertex colors"));
            }
            if strip[0] & 1 == 0
                && ar
                    .count("PaintedVertices")
                    .map_err(|e| format!("LOD {level} paint: {e}"))?
                    != 0
            {
                return Err(format!("LOD {level} contains painted vertices"));
            }
        }
        Ok(())
    }

    /// Deserialize bulk instance matrices and validate the layout of custom float channels.
    fn read(bytes: &[u8], package: &FPackage, item: &FObjectExport) -> Result<Self, String> {
        let mut ar = ULevel::native(bytes, item).map_err(|e| format!("Native component: {e}"))?;
        Self::skip_lods(&mut ar).map_err(|e| format!("Mesh LOD data: {e}"))?;
        let version = package
            .summary
            .fortnite_main
            .ok_or("Missing instance version")?;
        if version >= 166 && ar.boolean().map_err(|e| format!("Mesh paint flag: {e}"))? {
            return Err("Cooked paint data".into());
        }
        if ar
            .boolean()
            .map_err(|e| format!("Instance cooking flag: {e}"))?
        {
            return Err("Cooked instance data".into());
        }
        if version >= 115
            && !ar
                .boolean()
                .map_err(|e| format!("Instance data presence: {e}"))?
        {
            return Err("Instance data inherited from the class default".into());
        }
        let stride = ar
            .count("instance stride")
            .map_err(|e| format!("Matrix width: {e}"))?;
        let count = ar
            .count("instance count")
            .map_err(|e| format!("Matrix count: {e}"))?;
        if stride != 128 {
            return Err(format!("Unknown instance matrix size {stride}"));
        }
        let data = ar
            .take(
                count
                    .checked_mul(stride)
                    .ok_or("Instance length overflow")?,
            )
            .map_err(|e| format!("Instance array: {e}"))?;
        let mut transforms = Vec::with_capacity(count);
        for (i, row) in data.chunks_exact(stride).enumerate() {
            let values = FArchive::new(row)
                .doubles::<16>()
                .map_err(|e| format!("Matrix {i}: {e}"))?;
            let matrix = std::array::from_fn(|r| std::array::from_fn(|c| values[r * 4 + c]));
            transforms
                .push(FQuat::instance_transform(matrix).map_err(|e| format!("Instance {i}: {e}"))?);
        }
        let width = ar
            .count("custom stride")
            .map_err(|e| format!("Custom data width: {e}"))?;
        let n = ar
            .count("custom count")
            .map_err(|e| format!("Custom data count: {e}"))?;
        if width != 4 || n != 0 && (count == 0 || !n.is_multiple_of(count)) {
            return Err(format!(
                "Invalid custom data {n}x{width} for {count} instances"
            ));
        }
        let data = ar
            .take(n.checked_mul(width).ok_or("Custom data overflow")?)
            .map_err(|e| format!("Custom array: {e}"))?;
        let custom_data = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| f32::from_le_bytes(*word))
            .collect();
        Ok(Self {
            transforms,
            custom_data,
        })
    }
}

pub(crate) struct FBlueprintTemplates {
    pub text:
        std::collections::BTreeMap<String, Result<crate::text_render::FTextProperties, String>>,
    pub inherited: std::collections::BTreeSet<String>,
    pub components: std::collections::BTreeMap<String, Option<UStaticMeshComponent>>,
    pub primitives:
        std::collections::BTreeMap<String, crate::primitive_component::UPrimitiveComponent>,
    pub splines:
        std::collections::BTreeMap<String, crate::spline_mesh_component::USplineMeshComponent>,
    pub construction: std::collections::BTreeMap<String, Vec<String>>,
    pub parent: Option<String>,
}

/// Map construction script template export indices to serialized variable names.
pub(crate) fn construction_variables(
    bytes: &[u8],
    package: &FPackage,
) -> Result<std::collections::BTreeMap<i32, String>, String> {
    let mut variables = std::collections::BTreeMap::new();
    for node in &package.exports {
        if package.object(node.class) != Ok("SCS_Node") {
            continue;
        }
        let tags = FPropertyTag::read(bytes, package, node)
            .map_err(|e| format!("Construction node {}: {e}", node.name))?;
        let id = ULevel::reference(&tags, "ComponentTemplate")
            .map_err(|e| format!("Construction template: {e}"))?;
        if id > 0
            && let Some(tag) = tags
                .iter()
                .find(|tag| matches!(tag.name.as_str(), "VariableName" | "InternalVariableName"))
        {
            let variable = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Construction variable: {e}"))?;
            variables.insert(id, variable);
        }
    }
    Ok(variables)
}

/// Collect component templates created by the construction script outside the SCS tree.
fn construction_templates(
    bytes: &[u8],
    package: &FPackage,
) -> Result<std::collections::BTreeMap<String, Vec<String>>, String> {
    let mut names = std::collections::BTreeMap::<String, Vec<String>>::new();
    for class in &package.exports {
        if package.object(class.class) != Ok("BlueprintGeneratedClass") {
            continue;
        }
        let tags = FPropertyTag::read(bytes, package, class)
            .map_err(|e| format!("Generated class {}: {e}", class.name))?;
        for tag in tags.iter().filter(|t| t.name == "ComponentTemplates") {
            let mut ar = FArchive::new(tag.data);
            let count = ar
                .count("component templates")
                .map_err(|e| format!("Template count: {e}"))?;
            for i in 0..count {
                let id = ar
                    .i32("template")
                    .map_err(|e| format!("Template {i}: {e}"))?;
                if id <= 0 {
                    continue;
                }
                let export =
                    ULevel::export(package, id).map_err(|e| format!("Template {id}: {e}"))?;
                let kind = package
                    .object(export.class)
                    .map_err(|e| format!("Template class {id}: {e}"))?;
                names
                    .entry(kind.into())
                    .or_default()
                    .push(export.name.clone());
            }
        }
    }
    Ok(names)
}

impl FBlueprintTemplates {
    /// Resolve named templates before falling back to a unique construction node.
    pub(crate) fn mesh_template_name(&self, name: &str) -> Option<&str> {
        if let Some((key, _)) = self.components.get_key_value(name) {
            return Some(key);
        }
        let node = name.strip_prefix("NODE_Add")?;
        let node = if let Some((base, suffix)) = node.rsplit_once('_')
            && suffix.parse::<usize>().is_ok()
        {
            if let Some((key, _)) = self.components.get_key_value(&format!("NODE_Add{base}")) {
                return Some(key);
            }
            base
        } else {
            node
        };
        let (class, index) = node.rsplit_once('-')?;
        index.parse::<usize>().ok()?;
        let [template] = self.construction.get(class)?.as_slice() else {
            return None;
        };
        self.components
            .get_key_value(template)
            .map(|(key, _)| key.as_str())
    }
}

/// Read native mesh archetypes owned by a generated Blueprint class.
pub(crate) fn templates(path: &Path) -> Result<FBlueprintTemplates, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let package = FPackage::read(&bytes).map_err(|e| format!("Blueprint package: {e}"))?;
    let mut result = std::collections::BTreeMap::new();
    let construction = construction_templates(&bytes, &package)
        .map_err(|e| format!("AddComponent templates: {e}"))?;
    let mut inherited = std::collections::BTreeSet::new();
    let mut primitives = std::collections::BTreeMap::new();
    let mut splines = std::collections::BTreeMap::new();
    let mut text = std::collections::BTreeMap::new();
    let variables =
        construction_variables(&bytes, &package).map_err(|e| format!("Component names: {e}"))?;
    for (row, item) in package.exports.iter().enumerate() {
        let class = package
            .object(item.class)
            .map_err(|e| format!("Template class: {e}"))?;
        if class == "TextRenderComponent" {
            let fields = FPropertyTag::read(&bytes, &package, item)
                .map_err(|e| format!("Template {}: {e}", item.name))
                .and_then(|tags| crate::text_render::FTextProperties::read(&package, &tags));
            let name = item
                .name
                .strip_suffix("_GEN_VARIABLE")
                .unwrap_or(&item.name);
            if let Some(variable) = variables.get(&((row + 1) as i32)) {
                text.insert(variable.clone(), fields.clone());
            }
            text.insert(name.to_owned(), fields);
            continue;
        }
        if !matches!(
            class,
            "StaticMeshComponent"
                | "InstancedStaticMeshComponent"
                | "HierarchicalInstancedStaticMeshComponent"
                | "SplineMeshComponent"
        ) {
            continue;
        }
        let fields = FPropertyTag::read(&bytes, &package, item)
            .map_err(|e| format!("Template {}: {e}", item.name))?;
        let component = UStaticMeshComponent::from_fields(&bytes, &package, &item.name, &fields)
            .map_err(|e| format!("Template {}: {e}", item.name))?;
        let name = item
            .name
            .strip_suffix("_GEN_VARIABLE")
            .unwrap_or(&item.name);
        let primitive = if let Some(mesh) = &component {
            mesh.primitive
        } else {
            crate::primitive_component::UPrimitiveComponent::from_mesh_fields(&package, &fields)
                .map_err(|e| format!("Read inherited mesh settings on {name}: {e}"))?
        };
        primitives.insert(name.to_owned(), primitive);
        if let Some(variable) = variables.get(&((row + 1) as i32)) {
            primitives.insert(variable.clone(), primitive);
            result.insert(variable.clone(), component.clone());
        }
        if class == "SplineMeshComponent" {
            let spline =
                crate::spline_mesh_component::USplineMeshComponent::read(&package, &fields)
                    .map_err(|e| format!("Spline template {name}: {e}"))?;
            if let Some(variable) = variables.get(&((row + 1) as i32)) {
                splines.insert(variable.clone(), spline.clone());
            }
            splines.insert(name.to_owned(), spline);
        }
        if component.is_none() && !fields.iter().any(|field| field.name == "StaticMesh") {
            inherited.insert(name.to_owned());
            if let Some(variable) = variables.get(&((row + 1) as i32)) {
                inherited.insert(variable.clone());
            }
        }
        result.insert(name.to_owned(), component);
    }
    let mut parent = None;
    for class in &package.exports {
        if class.super_index >= 0
            || !class.name.ends_with("_C")
            || package.object(class.class) != Ok("BlueprintGeneratedClass")
        {
            continue;
        }
        let base = package
            .object(class.super_index)
            .map_err(|e| format!("Superclass {}: {e}", class.name))?;
        if base.ends_with("_C") {
            parent = package
                .imported_package(class.super_index)
                .map_err(|e| format!("Parent package {base}: {e}"))?
                .map(str::to_owned);
        }
        break;
    }
    Ok(FBlueprintTemplates {
        inherited,
        splines,
        construction,
        components: result,
        primitives,
        text,
        parent,
    })
}
