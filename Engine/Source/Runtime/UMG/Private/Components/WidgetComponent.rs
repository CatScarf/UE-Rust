use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use ue_core::archive::FArchive;
use ue_core::paths::FPaths;
use ue_core::transform::{FQuat, FTransform};
use ue_engine::partition::UWorldPartition;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWidgetSpace {
    #[default]
    World,
    Screen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWidgetTimingPolicy {
    #[default]
    RealTime,
    GameTime,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWidgetBlendMode {
    Opaque,
    #[default]
    Masked,
    Transparent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWidgetGeometryMode {
    #[default]
    Plane,
    Cylinder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWindowVisibility {
    Visible,
    #[default]
    SelfHitTestInvisible,
}

#[derive(Clone, Debug)]
pub struct UWidgetComponent {
    pub owner: usize,
    pub component_name: String,
    pub space: EWidgetSpace,
    pub timing_policy: EWidgetTimingPolicy,
    pub widget_class: Option<String>,
    pub draw_size: [i32; 2],
    pub pivot: [f64; 2],
    pub window_visibility: EWindowVisibility,
    pub blend_mode: EWidgetBlendMode,
    pub geometry_mode: EWidgetGeometryMode,
    pub two_sided: bool,
    pub visible: bool,
    pub relative: FTransform,
    pub world_transform: FTransform,
}

impl Default for UWidgetComponent {
    /// Initialize UE default WidgetComponent settings before Blueprint or instance overrides.
    fn default() -> Self {
        Self {
            owner: 0,
            component_name: String::new(),
            space: EWidgetSpace::World,
            timing_policy: EWidgetTimingPolicy::RealTime,
            widget_class: None,
            draw_size: [500, 500],
            pivot: [0.5, 0.5],
            window_visibility: EWindowVisibility::SelfHitTestInvisible,
            blend_mode: EWidgetBlendMode::Masked,
            geometry_mode: EWidgetGeometryMode::Plane,
            two_sided: false,
            visible: true,
            relative: FTransform::identity(),
            world_transform: FTransform::identity(),
        }
    }
}

#[derive(Clone, Copy)]
struct FPoseOverride {
    pose: FTransform,
    has_translation: bool,
    has_rotation: bool,
    has_scale: bool,
}

impl Default for FPoseOverride {
    /// Initialize empty relative transform override flags.
    fn default() -> Self {
        Self {
            pose: FTransform::identity(),
            has_translation: false,
            has_rotation: false,
            has_scale: false,
        }
    }
}

impl FPoseOverride {
    /// Read RelativeLocation, RelativeRotation, and RelativeScale3D tags when authored.
    fn read(tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut out = Self::default();
        for tag in tags {
            match tag.name.as_str() {
                "RelativeLocation" => {
                    out.pose.translation = decode_vector3(tag)?;
                    out.has_translation = true;
                }
                "RelativeRotation" => {
                    let rot = decode_vector3(tag)?;
                    out.pose.rotation = FQuat::from_rotator(rot);
                    out.has_rotation = true;
                }
                "RelativeScale3D" => {
                    out.pose.scale = decode_vector3(tag)?;
                    out.has_scale = true;
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// Overlay child transform channels onto an inherited parent template pose.
    fn over(&self, base: &Self) -> Self {
        Self {
            pose: FTransform {
                translation: if self.has_translation {
                    self.pose.translation
                } else {
                    base.pose.translation
                },
                rotation: if self.has_rotation {
                    self.pose.rotation
                } else {
                    base.pose.rotation
                },
                scale: if self.has_scale {
                    self.pose.scale
                } else {
                    base.pose.scale
                },
            },
            has_translation: self.has_translation || base.has_translation,
            has_rotation: self.has_rotation || base.has_rotation,
            has_scale: self.has_scale || base.has_scale,
        }
    }
}

#[derive(Default)]
struct FBlueprintWidgetClass {
    widgets: BTreeMap<String, (UWidgetComponent, FPoseOverride)>,
    poses: BTreeMap<String, FPoseOverride>,
    parent: Option<String>,
}

impl FBlueprintWidgetClass {
    /// Collect WidgetComponent templates and SCS variable names from a Blueprint package.
    fn read(file: &Path, package_name: &str) -> Result<Self, String> {
        let bytes = std::fs::read(file)
            .map_err(|e| format!("Read widget blueprint {}: {e}", file.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Read blueprint {package_name}: {e}"))?;
        let vars = read_scs_variables(&bytes, &package)?;
        let mut out = Self::default();
        for (row, exp) in package.exports.iter().enumerate() {
            let kind = package
                .object(exp.class)
                .map_err(|e| format!("Export class: {e}"))?;
            if kind == "BlueprintGeneratedClass"
                && exp.super_index < 0
                && package
                    .object(exp.super_index)
                    .is_ok_and(|s| s.ends_with("_C"))
            {
                out.parent = package
                    .imported_package(exp.super_index)
                    .map_err(|e| format!("Blueprint parent package: {e}"))?
                    .map(str::to_owned);
            }
            let id = (row + 1) as i32;
            let name = vars
                .get(&id)
                .map(String::as_str)
                .or_else(|| exp.name.strip_suffix("_GEN_VARIABLE"))
                .unwrap_or(exp.name.as_str());
            if kind == "WidgetComponent" || kind.ends_with("Component") {
                let tags = FPropertyTag::read(&bytes, &package, exp)
                    .map_err(|e| format!("Template {name}: {e}"))?;
                let pose = FPoseOverride::read(&tags)?;
                out.poses.insert(name.to_owned(), pose);
                if kind == "WidgetComponent" {
                    let mut template = UWidgetComponent::default();
                    template.apply_tags(&package, &tags)?;
                    out.widgets.insert(name.to_owned(), (template, pose));
                }
            }
        }
        Ok(out)
    }
}

struct FWidgetReadContext<'a> {
    content: &'a Path,
    bytes: &'a [u8],
    pkg: &'a FPackage,
    partition: &'a UWorldPartition,
    cache: &'a mut BTreeMap<String, FBlueprintWidgetClass>,
}

impl UWidgetComponent {
    /// Decode serialized UWidgetComponent properties onto this component.
    pub fn apply_tags(
        &mut self,
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in tags {
            match tag.name.as_str() {
                "Space" => self.space = parse_space(package, tag)?,
                "TimingPolicy" => self.timing_policy = parse_timing(package, tag)?,
                "BlendMode" => self.blend_mode = parse_blend(package, tag)?,
                "GeometryMode" => self.geometry_mode = parse_geometry(package, tag)?,
                "WindowVisibility" => self.window_visibility = parse_window_vis(package, tag)?,
                "WidgetClass" => {
                    let index = tag
                        .object_index()
                        .map_err(|e| format!("WidgetClass ref: {e}"))?;
                    if index != 0 {
                        self.widget_class = package
                            .imported_package(index)
                            .map_err(|e| format!("WidgetClass package: {e}"))?
                            .map(str::to_owned);
                    }
                }
                "DrawSize" => self.draw_size = decode_int_point(tag)?,
                "Pivot" => self.pivot = decode_vector2(tag)?,
                "bIsTwoSided" => self.two_sided = tag.flags & 16 != 0,
                "bVisible" => self.visible = tag.flags & 16 != 0,
                _ => {}
            }
        }
        Ok(())
    }

    /// Collect all map WidgetComponents while merging Blueprint SCS defaults and attachments.
    pub fn read_map(
        content: &Path,
        map_bytes: &[u8],
        partition: &UWorldPartition,
    ) -> Result<Vec<Self>, String> {
        let level = partition
            .persistent_level
            .as_ref()
            .ok_or("Missing persistent level for WidgetComponent")?;
        let pkg = FPackage::read(map_bytes).map_err(|e| format!("Read map package: {e}"))?;
        let owners: BTreeMap<i32, usize> = level
            .actor_exports
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let mut cache: BTreeMap<String, FBlueprintWidgetClass> = BTreeMap::new();
        let mut ctx = FWidgetReadContext {
            content,
            bytes: map_bytes,
            pkg: &pkg,
            partition,
            cache: &mut cache,
        };
        let mut result = Vec::new();
        for (row, exp) in pkg.exports.iter().enumerate() {
            let Some(&owner) = owners.get(&exp.outer) else {
                continue;
            };
            if pkg.object(exp.class) != Ok("WidgetComponent") {
                continue;
            }
            let comp = Self::build_instance(&mut ctx, exp, (row + 1) as i32, owner)?;
            result.push(comp);
        }
        Ok(result)
    }

    /// Assemble one placed WidgetComponent from its Blueprint hierarchy and map overrides.
    fn build_instance(
        ctx: &mut FWidgetReadContext<'_>,
        exp: &FObjectExport,
        comp_id: i32,
        owner: usize,
    ) -> Result<Self, String> {
        let chain = load_blueprint_chain(ctx.content, ctx.pkg, exp.outer, ctx.cache)?;
        let mut widget = Self::default();
        let mut pose = FPoseOverride::default();
        for bp in chain.iter().rev() {
            if let Some((base, base_pose)) = find_widget_template(bp, &exp.name) {
                widget = base.clone();
                pose = pose.over(base_pose);
            }
        }
        let tags = FPropertyTag::read(ctx.bytes, ctx.pkg, exp)
            .map_err(|e| format!("WidgetComponent {}: {e}", exp.name))?;
        widget.apply_tags(ctx.pkg, &tags)?;
        widget.owner = owner;
        widget.component_name = exp.name.clone();
        let inst_pose = FPoseOverride::read(&tags)?;
        pose = inst_pose.over(&pose);
        let root_id = actor_root_export(ctx.bytes, ctx.pkg, exp.outer)?;
        let actor_tf = ctx.partition.transforms[owner];
        if comp_id == root_id {
            widget.relative = FTransform::identity();
            widget.world_transform = actor_tf;
        } else {
            let rel = resolve_attachment_pose(
                ctx.bytes, ctx.pkg, exp, root_id, pose.pose, &tags, &chain,
            )?;
            widget.relative = rel;
            widget.world_transform = actor_tf.child(rel, [false; 3]);
        }
        Ok(widget)
    }

    /// Compute local bounding center and half-extents matching UWidgetComponent::CalcBounds.
    pub fn local_bounds(&self) -> ([f64; 3], [f64; 3]) {
        if self.space == EWidgetSpace::Screen {
            return ([0.0; 3], [0.0; 3]);
        }
        let w = f64::from(self.draw_size[0]);
        let h = f64::from(self.draw_size[1]);
        let origin = [
            0.5,
            -(w * 0.5) + w * self.pivot[0],
            -(h * 0.5) + h * self.pivot[1],
        ];
        (origin, [1.0, w * 0.5, h * 0.5])
    }

    /// Compute the four world-space quad corners for planar widgets.
    pub fn world_quad_corners(&self) -> Option<[[f64; 3]; 4]> {
        if self.space == EWidgetSpace::Screen || self.geometry_mode != EWidgetGeometryMode::Plane {
            return None;
        }
        let w = f64::from(self.draw_size[0]);
        let h = f64::from(self.draw_size[1]);
        let u = -w * self.pivot[0];
        let v = -h * self.pivot[1];
        let ul = w * (1.0 - self.pivot[0]);
        let vl = h * (1.0 - self.pivot[1]);
        let local = [
            [0.0, -u, -v],
            [0.0, -u, -vl],
            [0.0, -ul, -vl],
            [0.0, -ul, -v],
        ];
        Some(local.map(|p| self.world_transform.position(p)))
    }

    /// Project a world hit point into DrawSize pixel space via Pivot alignment.
    pub fn local_hit_location(&self, world_hit: [f64; 3]) -> [f64; 2] {
        let local = self.world_transform.inverse_position(world_hit);
        [
            -local[1] + f64::from(self.draw_size[0]) * self.pivot[0],
            -local[2] + f64::from(self.draw_size[1]) * self.pivot[1],
        ]
    }
}

/// Collect SCS_Node and InheritableComponentHandler ComponentTemplate variable names.
fn read_scs_variables(bytes: &[u8], pkg: &FPackage) -> Result<BTreeMap<i32, String>, String> {
    let mut vars = BTreeMap::new();
    for exp in &pkg.exports {
        let cls = pkg.object(exp.class).unwrap_or("");
        if cls == "SCS_Node" {
            let tags = FPropertyTag::read(bytes, pkg, exp)
                .map_err(|e| format!("SCS_Node {}: {e}", exp.name))?;
            let template = tags
                .iter()
                .find(|t| t.name == "ComponentTemplate")
                .and_then(|t| t.object_index().ok())
                .unwrap_or(0);
            if template > 0
                && let Some(tag) = tags
                    .iter()
                    .find(|t| matches!(t.name.as_str(), "VariableName" | "InternalVariableName"))
            {
                let name = pkg
                    .names
                    .resolve(&mut FArchive::new(tag.data))
                    .map_err(|e| format!("SCS variable {}: {e}", exp.name))?;
                vars.insert(template, name);
            }
        } else if cls == "InheritableComponentHandler" {
            let tags = FPropertyTag::read(bytes, pkg, exp)
                .map_err(|e| format!("InheritableHandler {}: {e}", exp.name))?;
            insert_inheritable_vars(pkg, &tags, &mut vars)?;
        }
    }
    Ok(vars)
}

/// Extract ComponentTemplate variable names from InheritableComponentHandler::Records.
fn insert_inheritable_vars(
    pkg: &FPackage,
    tags: &[FPropertyTag<'_>],
    vars: &mut BTreeMap<i32, String>,
) -> Result<(), String> {
    let Some(records) = tags.iter().find(|t| t.name == "Records") else {
        return Ok(());
    };
    let entries = records
        .structures(
            &pkg.names,
            pkg.summary.property_version(),
            "ComponentOverrideRecord",
        )
        .map_err(|e| format!("Inheritable Records: {e}"))?;
    for entry in entries {
        let template = entry
            .iter()
            .find(|t| t.name == "ComponentTemplate")
            .and_then(|t| t.object_index().ok())
            .unwrap_or(0);
        if template <= 0 {
            continue;
        }
        let Some(key_tag) = entry.iter().find(|t| t.name == "ComponentKey") else {
            continue;
        };
        let key_fields = FPropertyTag::fields(
            &mut FArchive::new(key_tag.data),
            &pkg.names,
            pkg.summary.property_version(),
        )
        .map_err(|e| format!("ComponentKey: {e}"))?;
        if let Some(var_tag) = key_fields.iter().find(|t| t.name == "SCSVariableName") {
            let name = pkg
                .names
                .resolve(&mut FArchive::new(var_tag.data))
                .map_err(|e| format!("SCSVariableName: {e}"))?;
            vars.entry(template).or_insert(name);
        }
    }
    Ok(())
}

/// Load a Blueprint class inheritance chain from derived class to base classes.
fn load_blueprint_chain<'a>(
    content: &Path,
    pkg: &FPackage,
    actor_id: i32,
    cache: &'a mut BTreeMap<String, FBlueprintWidgetClass>,
) -> Result<Vec<&'a FBlueprintWidgetClass>, String> {
    let idx = usize::try_from(actor_id)
        .ok()
        .and_then(|i| i.checked_sub(1))
        .ok_or("Invalid actor export id")?;
    let actor = pkg.exports.get(idx).ok_or("Missing actor export")?;
    if actor.class >= 0 || !pkg.object(actor.class).is_ok_and(|s| s.ends_with("_C")) {
        return Ok(Vec::new());
    }
    let mut current = pkg
        .imported_package(actor.class)
        .map_err(|e| format!("Actor class package: {e}"))?
        .map(str::to_owned);
    let mut paths = Vec::new();
    let mut seen = BTreeSet::new();
    while let Some(path) = current {
        if !seen.insert(path.clone()) {
            return Err(format!("Circular widget blueprint hierarchy {path}"));
        }
        if !path.starts_with("/Game/") {
            break;
        }
        let Ok(file) = FPaths::game_asset(content, &path) else {
            break;
        };
        if !file.is_file() {
            break;
        }
        if !cache.contains_key(&path) {
            cache.insert(path.clone(), FBlueprintWidgetClass::read(&file, &path)?);
        }
        let next = cache[&path].parent.clone();
        paths.push(path);
        current = next;
    }
    Ok(paths.into_iter().filter_map(|p| cache.get(&p)).collect())
}

/// Match a WidgetComponent export name against Blueprint SCS templates.
fn find_widget_template<'a>(
    bp: &'a FBlueprintWidgetClass,
    name: &str,
) -> Option<&'a (UWidgetComponent, FPoseOverride)> {
    bp.widgets.get(name).or_else(|| {
        (bp.widgets.len() == 1)
            .then(|| bp.widgets.values().next())
            .flatten()
    })
}

/// Resolve an actor's serialized RootComponent export index.
fn actor_root_export(bytes: &[u8], pkg: &FPackage, actor_id: i32) -> Result<i32, String> {
    let idx = usize::try_from(actor_id)
        .ok()
        .and_then(|i| i.checked_sub(1))
        .ok_or("Invalid owner export index")?;
    let actor = pkg.exports.get(idx).ok_or("Missing actor owner")?;
    let tags = FPropertyTag::read(bytes, pkg, actor)
        .map_err(|e| format!("Read actor root {}: {e}", actor.name))?;
    Ok(tags
        .iter()
        .find(|t| t.name == "RootComponent")
        .and_then(|t| t.object_index().ok())
        .unwrap_or(0))
}

/// Compose component-relative transforms along AttachParent up to RootComponent.
fn resolve_attachment_pose(
    bytes: &[u8],
    pkg: &FPackage,
    item: &FObjectExport,
    root_id: i32,
    initial_pose: FTransform,
    fields: &[FPropertyTag<'_>],
    chain: &[&FBlueprintWidgetClass],
) -> Result<FTransform, String> {
    let mut poses = vec![initial_pose];
    let mut parent = fields
        .iter()
        .find(|t| t.name == "AttachParent")
        .and_then(|t| t.object_index().ok())
        .unwrap_or(0);
    let mut seen = BTreeSet::new();
    while parent != 0 && parent != root_id {
        if !seen.insert(parent) {
            return Err("WidgetComponent attachment cycle".into());
        }
        let pidx = usize::try_from(parent)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .ok_or("Invalid AttachParent index")?;
        let pexp = pkg.exports.get(pidx).ok_or("Missing AttachParent export")?;
        if pexp.outer != item.outer {
            break;
        }
        let ptags = FPropertyTag::read(bytes, pkg, pexp)?;
        let mut ppose = FPoseOverride::default();
        for bp in chain.iter().rev() {
            if let Some(base) = bp.poses.get(&pexp.name) {
                ppose = ppose.over(base);
            }
        }
        ppose = FPoseOverride::read(&ptags)?.over(&ppose);
        poses.push(ppose.pose);
        parent = ptags
            .iter()
            .find(|t| t.name == "AttachParent")
            .and_then(|t| t.object_index().ok())
            .unwrap_or(0);
    }
    let mut combined = FTransform::identity();
    for step in poses.into_iter().rev() {
        combined = combined.child(step, [false; 3]);
    }
    Ok(combined)
}

/// Decode a finite 2D integer point payload.
fn decode_int_point(tag: &FPropertyTag<'_>) -> Result<[i32; 2], String> {
    let (chunks, tail) = tag.data.as_chunks::<4>();
    if !tail.is_empty() || chunks.len() != 2 {
        return Err(format!("Invalid IntPoint in {}", tag.name));
    }
    Ok([i32::from_le_bytes(chunks[0]), i32::from_le_bytes(chunks[1])])
}

/// Decode a finite FVector2D payload from either float32 or double representation.
fn decode_vector2(tag: &FPropertyTag<'_>) -> Result<[f64; 2], String> {
    let v = if tag.data.len() == 16 {
        FArchive::new(tag.data)
            .doubles::<2>()
            .map_err(|e| format!("Read vec2d {}: {e}", tag.name))?
    } else if tag.data.len() == 8 {
        let mut out = [0.0; 2];
        for (dst, c) in out.iter_mut().zip(tag.data.as_chunks::<4>().0) {
            *dst = f64::from(f32::from_le_bytes(*c));
        }
        out
    } else {
        return Err(format!("Invalid Vector2D width in {}", tag.name));
    };
    if !v.iter().all(|c| c.is_finite()) {
        return Err(format!("Non-finite Vector2D in {}", tag.name));
    }
    Ok(v)
}

/// Decode a finite FVector or FRotator payload from float32 or LWC double representation.
fn decode_vector3(tag: &FPropertyTag<'_>) -> Result<[f64; 3], String> {
    let v = if tag.data.len() == 24 {
        FArchive::new(tag.data)
            .doubles::<3>()
            .map_err(|e| format!("Read vec3d {}: {e}", tag.name))?
    } else if tag.data.len() == 12 {
        let mut out = [0.0; 3];
        for (dst, c) in out.iter_mut().zip(tag.data.as_chunks::<4>().0) {
            *dst = f64::from(f32::from_le_bytes(*c));
        }
        out
    } else {
        return Err(format!("Invalid Vector width in {}", tag.name));
    };
    if !v.iter().all(|c| c.is_finite()) {
        return Err(format!("Non-finite Vector in {}", tag.name));
    }
    Ok(v)
}

/// Read an enum tail identifier from EnumProperty/ByteProperty data.
fn enum_variant(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<String, String> {
    if tag.data.len() == 1 {
        return Ok(tag.data[0].to_string());
    }
    package
        .names
        .resolve(&mut FArchive::new(tag.data))
        .map_err(|e| format!("Read enum {}: {e}", tag.name))
}

/// Parse EWidgetSpace.
fn parse_space(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<EWidgetSpace, String> {
    let raw = enum_variant(package, tag)?;
    Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
        "World" | "0" => EWidgetSpace::World,
        "Screen" | "1" => EWidgetSpace::Screen,
        other => return Err(format!("Unknown EWidgetSpace {other}")),
    })
}

/// Parse EWidgetTimingPolicy.
fn parse_timing(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<EWidgetTimingPolicy, String> {
    let raw = enum_variant(package, tag)?;
    Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
        "RealTime" | "0" => EWidgetTimingPolicy::RealTime,
        "GameTime" | "1" => EWidgetTimingPolicy::GameTime,
        other => return Err(format!("Unknown EWidgetTimingPolicy {other}")),
    })
}

/// Parse EWidgetBlendMode.
fn parse_blend(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<EWidgetBlendMode, String> {
    let raw = enum_variant(package, tag)?;
    Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
        "Opaque" | "0" => EWidgetBlendMode::Opaque,
        "Masked" | "1" => EWidgetBlendMode::Masked,
        "Transparent" | "2" => EWidgetBlendMode::Transparent,
        other => return Err(format!("Unknown EWidgetBlendMode {other}")),
    })
}

/// Parse EWidgetGeometryMode.
fn parse_geometry(
    package: &FPackage,
    tag: &FPropertyTag<'_>,
) -> Result<EWidgetGeometryMode, String> {
    let raw = enum_variant(package, tag)?;
    Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
        "Plane" | "0" => EWidgetGeometryMode::Plane,
        "Cylinder" | "1" => EWidgetGeometryMode::Cylinder,
        other => return Err(format!("Unknown EWidgetGeometryMode {other}")),
    })
}

/// Parse EWindowVisibility.
fn parse_window_vis(
    package: &FPackage,
    tag: &FPropertyTag<'_>,
) -> Result<EWindowVisibility, String> {
    let raw = enum_variant(package, tag)?;
    Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
        "Visible" | "0" => EWindowVisibility::Visible,
        "SelfHitTestInvisible" | "1" => EWindowVisibility::SelfHitTestInvisible,
        other => return Err(format!("Unknown EWindowVisibility {other}")),
    })
}
