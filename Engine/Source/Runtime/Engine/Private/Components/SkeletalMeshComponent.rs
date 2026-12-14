use crate::camera_component::UCameraComponent;
use crate::{
    anim_blueprint_generated_class::{
        FAnimInstanceProxy, FAnimMovementSnapshot, FAnimNodeCopyPoseFromMesh,
        UAnimBlueprintGeneratedClass, UAnimInstance,
    },
    anim_sequence::UAnimSequence,
    blend_space::UBlendSpace,
    bone_pose::{FCSPose, FSkeletonToMeshLinkup},
    game_mode_base::FGameClass,
    skeletal_mesh::USkeletalMesh,
    skeleton::USkeleton,
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::Path;
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

#[derive(Default)]
pub struct FCharacterMeshDefaults {
    body: FMeshTemplate,
    attached: Vec<FMeshTemplate>,
}

struct FMeshTemplate {
    name: String,
    mesh: Option<FGameClass>,
    class: Option<FGameClass>,
    relative: FTransform,
    first_person: bool,
    owner_no_see: bool,
    only_owner_see: bool,
    blueprint: bool,
    camera: Option<UCameraComponent>,
}

impl Default for FMeshTemplate {
    /// Start with an unattached component and the native animation blueprint mode.
    fn default() -> Self {
        Self {
            name: String::new(),
            mesh: None,
            class: None,
            relative: FTransform::identity(),
            first_person: false,
            owner_no_see: false,
            only_owner_see: false,
            blueprint: true,
            camera: None,
        }
    }
}

/// Decode a reflected object property in the containing package's index space.
pub(crate) fn index(field: &FPropertyTag<'_>) -> Result<i32, String> {
    Ok(i32::from_le_bytes(
        field
            .data
            .try_into()
            .map_err(|e| format!("Reference {}: {e}", field.name))?,
    ))
}

/// Resolve a reflected FName without dropping its instance number.
pub(crate) fn name(field: &FPropertyTag<'_>, pkg: &FPackage) -> Result<String, String> {
    pkg.names
        .resolve(&mut FArchive::new(field.data))
        .map_err(|e| format!("Name {}: {e}", field.name))
}

/// Read the three large-world coordinates of a vector or rotator.
pub(crate) fn vector(field: &FPropertyTag<'_>) -> Result<[f64; 3], String> {
    if field.data.len() != 24 {
        return Err(format!("Invalid vector {}", field.name));
    }
    let mut v = [0.; 3];
    for (dst, bytes) in v.iter_mut().zip(field.data.as_chunks::<8>().0) {
        *dst = f64::from_le_bytes(*bytes);
        if !dst.is_finite() {
            return Err(format!("Nonfinite {}", field.name));
        }
    }
    Ok(v)
}

impl FMeshTemplate {
    /// Merge overrides from a native default subobject or construction script template.
    fn apply(&mut self, bytes: &[u8], pkg: &FPackage, id: i32) -> Result<(), String> {
        let export = usize::try_from(id)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| pkg.exports.get(i))
            .ok_or_else(|| format!("Missing component {id}"))?;
        if pkg
            .object(export.class)
            .map_err(|e| format!("Mesh type: {e}"))?
            != "SkeletalMeshComponent"
        {
            return Err(format!("Unexpected mesh component {}", export.name));
        }
        self.name = export.name.clone();
        for field in FPropertyTag::read(bytes, pkg, export)
            .map_err(|e| format!("Template {}: {e}", self.name))?
        {
            match field.name.as_str() {
                "SkeletalMesh" | "SkinnedAsset" | "AnimClass" => {
                    let id = index(&field).map_err(|e| format!("Asset index: {e}"))?;
                    let value = if id == 0 {
                        None
                    } else {
                        let package = pkg
                            .imported_package(id)
                            .map_err(|e| format!("Asset package: {e}"))?
                            .ok_or("Expected imported mesh asset")?;
                        let name = pkg.object(id).map_err(|e| format!("Asset name: {e}"))?;
                        Some(FGameClass {
                            package: package.into(),
                            name: name.into(),
                        })
                    };
                    if field.name == "AnimClass" {
                        self.class = value
                    } else {
                        self.mesh = value
                    }
                }
                "FirstPersonPrimitiveType" => {
                    self.first_person = name(&field, pkg)
                        .map_err(|e| format!("First-person primitive: {e}"))?
                        .ends_with("::FirstPerson")
                }
                "AnimationMode" => {
                    self.blueprint = name(&field, pkg)
                        .map_err(|e| format!("Animation mode: {e}"))?
                        .ends_with("AnimationBlueprint")
                }
                "RelativeLocation" => {
                    self.relative.translation =
                        vector(&field).map_err(|e| format!("Location: {e}"))?
                }
                "RelativeRotation" => {
                    self.relative.rotation =
                        FQuat::from_rotator(vector(&field).map_err(|e| format!("Rotation: {e}"))?)
                }
                "RelativeScale3D" => {
                    self.relative.scale = vector(&field).map_err(|e| format!("Scale: {e}"))?
                }
                "bOwnerNoSee" => self.owner_no_see = field.flags & 16 != 0,
                "bOnlyOwnerSee" => self.only_owner_see = field.flags & 16 != 0,
                _ => {}
            }
        }
        Ok(())
    }

    /// Resolve the skeletal mesh and check the skeleton used by its animation class.
    fn load_mesh(
        &self,
        content: &Path,
        path: &str,
        skeleton: &USkeleton,
    ) -> Result<USkeletalMesh, String> {
        let asset = self.mesh.as_ref().ok_or("Missing skeletal mesh")?;
        let mut mesh = read(content, &asset.package, USkeletalMesh::read)
            .map_err(|e| format!("Mesh {}: {e}", asset.name))?;
        if mesh.name != asset.name || mesh.skeleton.as_deref() != Some(path) {
            return Err(format!(
                "{} does not match {} on {path}",
                mesh.name, asset.name
            ));
        }
        mesh.bind(skeleton)
            .map_err(|e| format!("Mesh hierarchy: {e}"))?;
        Ok(mesh)
    }
}

impl FCharacterMeshDefaults {
    /// Select the actual character Mesh reference before inspecting its attached components.
    pub fn apply(&mut self, bytes: &[u8], pkg: &FPackage, owner: i32) -> Result<(), String> {
        let cdo = pkg
            .exports
            .iter()
            .find(|e| e.class == owner && e.outer == 0 && e.name.starts_with("Default__"))
            .ok_or("Missing character CDO")?;
        let tags = FPropertyTag::read(bytes, pkg, cdo)
            .map_err(|e| format!("Character mesh defaults: {e}"))?;
        if let Some(field) = tags.iter().find(|t| t.name == "Mesh") {
            let id = index(field).map_err(|e| format!("Character mesh: {e}"))?;
            if id == 0 {
                *self = Self::default();
                return Ok(());
            }
            self.body
                .apply(bytes, pkg, id)
                .map_err(|e| format!("Character body: {e}"))?;
        }
        if self.body.name.is_empty() {
            return Ok(());
        }
        for export in &pkg.exports {
            if pkg
                .object(export.class)
                .map_err(|e| format!("Construction node: {e}"))?
                != "SCS_Node"
            {
                continue;
            }
            let tags = FPropertyTag::read(bytes, pkg, export)
                .map_err(|e| format!("Construction defaults: {e}"))?;
            let get = |key: &str| tags.iter().find(|t| t.name == key);
            let Some(parent) = get("ParentComponentOrVariableName") else {
                continue;
            };
            if name(parent, pkg).map_err(|e| format!("Attach parent: {e}"))? != self.body.name {
                continue;
            }
            let kind = index(get("ComponentClass").ok_or("No component class")?)
                .map_err(|e| format!("Component type: {e}"))?;
            if pkg
                .object(kind)
                .map_err(|e| format!("Construction class: {e}"))?
                != "SkeletalMeshComponent"
            {
                continue;
            }
            let id = index(get("ComponentTemplate").ok_or("Missing construction template")?)
                .map_err(|e| format!("Template index: {e}"))?;
            let mut child = FMeshTemplate::default();
            child
                .apply(bytes, pkg, id)
                .map_err(|e| format!("Attached mesh: {e}"))?;
            child.camera = UCameraComponent::attached(bytes, pkg, &tags)
                .map_err(|e| format!("Attachment camera: {e}"))?;
            if let Some(existing) = self.attached.iter_mut().find(|t| t.name == child.name) {
                *existing = child
            } else {
                self.attached.push(child)
            }
        }
        Ok(())
    }

    /// Load the animation package and mesh reference hierarchies for a playable pawn.
    pub fn load(self, content: &Path) -> Result<Option<FCharacterMeshAssets>, String> {
        let Some(class) = self
            .body
            .class
            .as_ref()
            .filter(|_| self.body.blueprint && self.body.mesh.is_some())
        else {
            return Ok(None);
        };
        let (bytes, pkg) =
            package(content, &class.package).map_err(|e| format!("Animation class: {e}"))?;
        let graph = UAnimBlueprintGeneratedClass::read(&bytes, &pkg)
            .map_err(|e| format!("Read {}: {e}", class.name))?;
        if pkg
            .object(graph.owner)
            .map_err(|e| format!("Class name: {e}"))?
            != class.name
        {
            return Err(format!("Missing animation class {}", class.name));
        }
        let skeleton = read(content, &graph.skeleton, USkeleton::read)
            .map_err(|e| format!("Character skeleton: {e}"))?;
        let mesh = self
            .body
            .load_mesh(content, &graph.skeleton, &skeleton)
            .map_err(|e| format!("Main mesh: {e}"))?;
        let mut children = Vec::new();
        for child in self.attached {
            let Some(class) = child
                .class
                .as_ref()
                .filter(|_| child.blueprint && child.mesh.is_some())
            else {
                continue;
            };
            let child_mesh = child
                .load_mesh(content, &graph.skeleton, &skeleton)
                .map_err(|e| format!("Child mesh: {e}"))?;
            let (data, header) =
                package(content, &class.package).map_err(|e| format!("Child animation: {e}"))?;
            let node = FAnimNodeCopyPoseFromMesh::bind(
                &data,
                &header,
                &class.name,
                &mesh.reference_skeleton,
                &child_mesh.reference_skeleton,
            )
            .map_err(|e| format!("Bind {}: {e}", child.name))?;
            children.push((child, child_mesh, node));
        }
        Ok(Some(FCharacterMeshAssets {
            bytes,
            pkg,
            skeleton,
            mesh,
            body: self.body,
            children,
        }))
    }
}

/// Resolve mounted game packages using the same path checks as pawn and controller classes.
fn package(content: &Path, path: &str) -> Result<(Vec<u8>, FPackage), String> {
    let file = FGameClass {
        package: path.to_owned(),
        name: String::new(),
    }
    .file(content)
    .map_err(|e| format!("Resolve {path}: {e}"))?;
    let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
    let pkg = FPackage::read(&bytes).map_err(|e| format!("Header {path}: {e}"))?;
    Ok((bytes, pkg))
}

/// Decode an animation dependency with package-specific error context.
fn read<T>(
    content: &Path,
    path: &str,
    decode: impl FnOnce(&[u8], &FPackage) -> Result<T, String>,
) -> Result<T, String> {
    let (bytes, pkg) = package(content, path).map_err(|e| format!("Open dependency: {e}"))?;
    decode(&bytes, &pkg).map_err(|e| format!("Decode {path}: {e}"))
}

pub struct FCharacterMeshAssets {
    bytes: Vec<u8>,
    pkg: FPackage,
    skeleton: USkeleton,
    mesh: USkeletalMesh,
    body: FMeshTemplate,
    children: Vec<(FMeshTemplate, USkeletalMesh, FAnimNodeCopyPoseFromMesh)>,
}

pub type FSkeletalRenderModel = (
    crate::skeletal_mesh_model::FSkeletalMeshModel,
    Vec<Option<crate::material_compiler::FMaterialVertexColors>>,
);

pub struct USkeletalMeshComponent<'a> {
    template: &'a FMeshTemplate,
    pub mesh: &'a USkeletalMesh,
    pose: FCSPose<'a>,
    world: FTransform,
}

impl<'a> USkeletalMeshComponent<'a> {
    /// Allocate a reusable pose buffer for this mesh's reduced reference hierarchy.
    fn new(template: &'a FMeshTemplate, mesh: &'a USkeletalMesh) -> Self {
        Self {
            template,
            mesh,
            pose: FCSPose::new(&mesh.reference_skeleton),
            world: template.relative,
        }
    }

    /// Return the mounted package backing the component's render data.
    pub fn mesh_asset(&self) -> Option<&FGameClass> {
        self.template.mesh.as_ref()
    }

    /// Apply owner lens correction only to first-person primitives.
    pub fn first_person(&self) -> bool {
        self.template.first_person
    }

    /// Read imported LODs only when a game view requests geometry for this component.
    pub fn render_model(&self, content: &Path) -> Result<FSkeletalRenderModel, String> {
        use crate::material_input::FMaterialGraph;
        let asset = self.mesh_asset().ok_or("Missing component mesh import")?;
        let (bytes, pkg) =
            package(content, &asset.package).map_err(|e| format!("Render package: {e}"))?;
        let model = crate::skeletal_mesh_model::FSkeletalMeshModel::read(&bytes, &pkg)
            .map_err(|e| format!("LOD {}: {e}", self.mesh.name))?;
        if model.mesh.name != self.mesh.name
            || model.mesh.reference_skeleton.raw_count() != self.mesh.reference_skeleton.raw_count()
        {
            return Err(format!("Mesh {} changed after binding", self.mesh.name));
        }
        let resolve = |path: &str| {
            if !path.starts_with("/Game/") {
                return Ok(None);
            }
            let file = FGameClass {
                package: path.into(),
                name: String::new(),
            }
            .file(content)
            .map_err(|e| format!("Surface path: {e}"))?;
            Ok(Some(file))
        };
        let mut colors = Vec::new();
        for slot in &model.mesh.materials {
            let mut color = None;
            if slot.material < 0
                && let Some(path) = pkg
                    .imported_package(slot.material)
                    .map_err(|e| format!("Material reference: {e}"))?
                && let Some(file) =
                    resolve(path).map_err(|e: String| format!("Material location: {e}"))?
            {
                match FMaterialGraph::vertex_colors(&file, path, resolve) {
                    Ok(program) => color = Some(program),
                    Err(error) => {
                        tracing::warn!(path,%error,"Using imported skeletal mesh vertex colors")
                    }
                }
            }
            colors.push(color);
        }
        Ok((model, colors))
    }

    /// Apply the component visibility flags for the current view owner.
    pub fn visible_to(&self, owner: bool) -> bool {
        if owner {
            !self.template.owner_no_see
        } else {
            !self.template.only_owner_see
        }
    }

    /// Expose the current component space pose without copying its bone buffer.
    pub fn transforms(&self) -> &[FTransform] {
        self.pose.component()
    }

    /// Compose the current animated bone with the component's world transform.
    pub fn bone_world(&self, name: &str) -> Option<FTransform> {
        let index = self.mesh.reference_skeleton.find_bone_index(name)?;
        Some(self.world.child(*self.transforms().get(index)?, [false; 3]))
    }

    /// Return a camera mounted on this component by the character construction script.
    pub fn camera(&self) -> Option<&UCameraComponent> {
        self.template.camera.as_ref()
    }

    /// Return the component's transform relative to the level origin.
    pub fn component_to_world(&self) -> FTransform {
        self.world
    }
}

struct FControlStage {
    inputs: Vec<(String, String)>,
    rig: control_rig::UControlRig,
}

pub struct FCharacterAnimation<'a> {
    controls: Vec<FControlStage>,
    script: UAnimInstance<'a>,
    proxy: FAnimInstanceProxy,
    root: usize,
    link: FSkeletonToMeshLinkup,
    pose: FCSPose<'a>,
    body: USkeletalMeshComponent<'a>,
    attached: Vec<(USkeletalMeshComponent<'a>, &'a FAnimNodeCopyPoseFromMesh)>,
}

impl FCharacterMeshAssets {
    /// Create fresh script state, asset player clocks and pose buffers for each possession.
    pub fn bind(
        &self,
        content: &Path,
        input: FAnimMovementSnapshot,
    ) -> Result<FCharacterAnimation<'_>, String> {
        let data = UAnimBlueprintGeneratedClass::read(&self.bytes, &self.pkg)
            .map_err(|e| format!("Link body graph: {e}"))?;
        let root = data
            .source_machine()
            .map_err(|e| format!("Body state machine: {e}"))?;
        let script = UAnimInstance::initialize_character(&self.bytes, &self.pkg, &data, input)
            .map_err(|e| format!("Initialize body: {e}"))?;
        let reference = &self.skeleton.reference_skeleton;
        let mut controls = Vec::new();
        for node in data.control_rigs().map_err(|e| format!("Rig stack: {e}"))? {
            let rig = read(content, &node.package, |bytes, pkg| {
                let bones = reference.bones()[..reference.raw_count()]
                    .iter()
                    .map(|b| (b.name.as_str(), b.parent_index));
                control_rig::UControlRig::bind(bytes, pkg, bones)
                    .map_err(|e| format!("Control rig binding: {e}"))
            })
            .map_err(|e| format!("Body rig {}: {e}", node.package))?;
            controls.push(FControlStage {
                inputs: node.inputs.clone(),
                rig,
            });
        }
        let proxy = FAnimInstanceProxy::bind(
            data,
            reference,
            |path| {
                read(content, path, UAnimSequence::read).map_err(|e| format!("Character clip: {e}"))
            },
            |path| {
                read(content, path, UBlendSpace::read)
                    .map_err(|e| format!("Character blend space: {e}"))
            },
        )
        .map_err(|e| format!("Bind body players: {e}"))?;
        let link = FSkeletonToMeshLinkup::build(reference, &self.mesh.reference_skeleton)
            .map_err(|e| format!("Body bones: {e}"))?;
        let attached = self
            .children
            .iter()
            .map(|(template, mesh, node)| (USkeletalMeshComponent::new(template, mesh), node))
            .collect();
        Ok(FCharacterAnimation {
            controls,
            script,
            proxy,
            root,
            link,
            pose: FCSPose::new(reference),
            body: USkeletalMeshComponent::new(&self.body, &self.mesh),
            attached,
        })
    }
}

impl FCharacterAnimation<'_> {
    /// Evaluate the state machine, then refresh attached pose consumers in parent order.
    pub fn tick(
        &mut self,
        input: FAnimMovementSnapshot,
        position: [f64; 3],
        world: &crate::UWorld,
        dt: f64,
    ) -> Result<(), String> {
        self.script
            .update_animation(&mut self.proxy, self.root, input, dt)
            .map_err(|e| format!("Body events: {e}"))?;
        self.proxy
            .evaluate_machine(self.root, &mut self.pose)
            .map_err(|e| format!("Body state pose: {e}"))?;

        let actor = FTransform {
            rotation: FQuat::from_rotator(input.rotation),
            translation: position,
            scale: [1.; 3],
        };
        self.body.world = actor.child(self.body.template.relative, [false; 3]);
        for stage in &mut self.controls {
            for (source, destination) in &stage.inputs {
                let Some(core_uobject::frame::Value::Bool(value)) = self.script.property(source)
                else {
                    return Err(format!("Missing exposed rig input {source}"));
                };
                stage
                    .rig
                    .set_bool(destination, *value)
                    .map_err(|e| format!("Update {destination}: {e}"))?;
            }
            self.pose
                .solve_rig(&mut stage.rig, world, self.body.world, dt as f32)
                .map_err(|e| format!("Character control graph: {e}"))?;
        }
        self.link
            .transfer(&self.pose, &mut self.body.pose)
            .map_err(|e| format!("Refresh body: {e}"))?;
        for (child, node) in &mut self.attached {
            node.evaluate(&self.body.pose, &mut child.pose)
                .map_err(|e| format!("Copy to {}: {e}", child.template.name))?;
            child.world = self.body.world.child(child.template.relative, [false; 3]);
        }
        Ok(())
    }

    /// Report the completed forward solve for each active rig on this character.
    pub fn rig_stats(&self) -> impl Iterator<Item = control_rig::FControlRigStats> + '_ {
        self.controls.iter().map(|stage| stage.rig.diagnostics)
    }

    /// Inspect all skeletal components in update order, including hidden source meshes.
    pub fn components(&self) -> impl Iterator<Item = &USkeletalMeshComponent<'_>> {
        std::iter::once(&self.body).chain(self.attached.iter().map(|(mesh, _)| mesh))
    }

    /// Return the current baked state of the machine reached from the graph output.
    pub fn state(&self) -> Option<&str> {
        let (index, _, _) = self.proxy.state(self.root)?;
        Some(
            &self
                .proxy
                .class
                .machines
                .get(self.root)?
                .states
                .get(index)?
                .name,
        )
    }
}
