use super::{FMeshDescription, FStaticMaterial, FStaticMeshInstance};
use crate::instanced_static_mesh::{self, FLevelMeshComponent};
use std::{collections::BTreeMap, path::PathBuf};
use ue_core::transform::FTransform;

type FTemplates = instanced_static_mesh::FBlueprintTemplates;

#[derive(Default)]
pub(super) struct FComponentTemplates {
    classes: BTreeMap<String, Result<FTemplates, String>>,
}

type FResolvedMesh = (
    String,
    Vec<Option<String>>,
    crate::body_instance::FBodyInstance,
    Option<Box<crate::spline_mesh_component::USplineMeshComponent>>,
    crate::primitive_component::UPrimitiveComponent,
);
impl FComponentTemplates {
    /// Apply text component archetypes from the generated class up to its native parent.
    pub(super) fn text(
        &mut self,
        component: &crate::text_render::UTextRenderComponent,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<crate::text_render::FTextProperties, String> {
        let mut properties = component.properties.clone();
        let mut visited = std::collections::BTreeSet::new();
        let mut current = component.blueprint.clone();
        while let Some(class) = current {
            if !visited.insert(class.clone()) {
                return Err(format!("Circular text class {class}"));
            }
            let table = self
                .classes
                .entry(class.clone())
                .or_insert_with(|| {
                    let path = resolve(&class)
                        .map_err(|e| format!("Find {class}: {e}"))?
                        .ok_or_else(|| format!("Missing {class}"))?;
                    instanced_static_mesh::templates(&path)
                        .map_err(|e| format!("Text class {class}: {e}"))
                })
                .as_ref()
                .map_err(|e| format!("Text defaults: {e}"))?;
            if let Some(template) = table.text.get(&component.name) {
                properties.inherit(
                    template
                        .as_ref()
                        .map_err(|e| format!("Text template {}: {e}", component.name))?,
                );
            }
            current = table.parent.clone();
        }
        Ok(properties)
    }

    /// Load the owning generated class once and apply instance overrides over its template.
    pub(super) fn resolve(
        &mut self,
        component: &FLevelMeshComponent,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Option<FResolvedMesh>, String> {
        let mut inherited = false;
        let mut template = None;
        let mut primitive = component.primitive;
        let mut spline = component.spline.clone();
        if let Some(class) = &component.blueprint {
            let mut visited = std::collections::BTreeSet::new();
            let mut class = class.clone();
            loop {
                if !visited.insert(class.clone()) {
                    return Err(format!("Circular Blueprint inheritance at {class}"));
                }
                let templates = self.classes.entry(class.clone()).or_insert_with(|| {
                    let path = resolve(&class)
                        .map_err(|e| format!("Find {class}: {e}"))?
                        .ok_or_else(|| format!("Missing {class}"))?;
                    instanced_static_mesh::templates(&path)
                        .map_err(|e| format!("Class {class}: {e}"))
                });
                match templates {
                    Ok(table) => {
                        if let Some(name) = table.mesh_template_name(&component.name) {
                            if let Some(base) = table.primitives.get(name) {
                                primitive.inherit(base);
                            }
                            if template.is_none() {
                                let item = table.components.get(name).ok_or_else(|| {
                                    format!("Missing mesh template {name} in {class}")
                                })?;
                                if item.is_none() && table.inherited.contains(name) {
                                    inherited = true;
                                } else if item.is_none() && component.mesh.is_none() {
                                    return Ok(None);
                                }
                                if let Some(s) = spline.as_mut()
                                    && let Some(base) = table.splines.get(name)
                                {
                                    s.inherit(base);
                                }
                                template = item.clone();
                            }
                        }
                        if let Some(parent) = &table.parent {
                            class = parent.clone();
                            continue;
                        }
                        break;
                    }
                    Err(e) if component.mesh.is_none() && template.is_none() => {
                        return Err(format!("Resolve {}: {e}", component.name));
                    }
                    Err(e) => {
                        tracing::warn!(%class,reason=%e,"Cannot inherit material slots");
                        break;
                    }
                }
            }
        }
        if inherited && component.mesh.is_none() && template.is_none() {
            return Ok(None);
        }
        let path = component
            .mesh
            .as_ref()
            .or_else(|| template.as_ref().map(|t| &t.mesh))
            .ok_or_else(|| {
                format!(
                    "No mesh on template {:?}/{}",
                    component.blueprint, component.name
                )
            })?;
        let overrides = component
            .overrides
            .as_ref()
            .or_else(|| template.as_ref().map(|t| &t.overrides))
            .cloned()
            .unwrap_or_default();
        let mut body = component.body.clone();
        if let Some(template) = &template {
            body.inherit(&template.body)
        }
        Ok(Some((path.clone(), overrides, body, spline, primitive)))
    }
}

#[derive(Default)]
pub(super) struct FActorMesh {
    pub mesh: FMeshDescription,
    pub slots: Vec<FStaticMaterial>,
    pub overrides: Vec<Option<String>>,
    pub custom_rows: Vec<Vec<f32>>,
    pub component_slots: BTreeMap<(i32, usize), Vec<usize>>,
    pub dynamic_slots: Vec<Option<i32>>,
    pub dynamic_materials: Option<crate::level::FDynamicSlots>,
}

impl FActorMesh {
    /// Round-trip the GPU basis while retaining double-precision translation.
    pub(super) fn render_pose(pose: FTransform) -> Result<FTransform, String> {
        if pose.scale.iter().any(|s| s.abs() < 1e-8) {
            return Ok(pose);
        }
        let rows = std::array::from_fn(|i| {
            let mut axis = [0.; 3];
            axis[i] = pose.scale[i];
            pose.rotation.rotate(axis).map(|v| v as f32)
        });
        let basis = render_core::FCompressedTransform::encode(rows)
            .map_err(|e| format!("Encode render instance: {e}"))?
            .decode();
        let mut matrix = [[0.; 4]; 4];
        for (row, axis) in matrix.iter_mut().zip(basis) {
            row[..3].copy_from_slice(&axis.map(f64::from));
        }
        matrix[3][..3].copy_from_slice(&pose.translation);
        matrix[3][3] = 1.;
        ue_core::transform::FQuat::instance_transform(matrix)
            .map_err(|e| format!("Recover render instance pose: {e}"))
    }

    /// Encode each component in world space before merging the actor's sections.
    pub(super) fn render_local(
        parent: FTransform,
        local: FTransform,
    ) -> Result<FTransform, String> {
        if local
            .scale
            .iter()
            .chain(&parent.scale)
            .any(|s| s.abs() < 1e-8)
        {
            return Ok(local);
        }
        let world = parent.child(local, [false; 3]);
        let render =
            Self::render_pose(world).map_err(|e| format!("Pack component instance: {e}"))?;
        let mut adjusted = render.relative_to(parent);
        adjusted.translation = local.translation;
        Ok(adjusted)
    }

    /// Build the terrain sections only when the world requests source geometry.
    pub(super) fn append_landscape(
        &mut self,
        path: &std::path::Path,
        owner: i32,
        collision: &mut crate::static_mesh_collision::FStaticMeshCollision,
        profiles: &crate::collision_profile::UCollisionProfile,
    ) -> Result<landscape::ALandscapeProxy, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("Read terrain {}: {e}", path.display()))?;
        let package = core_uobject::package::FPackage::read(&bytes)
            .map_err(|e| format!("Terrain package: {e}"))?;
        let proxy = landscape::ALandscapeProxy::read(&bytes, &package, owner)
            .map_err(|e| format!("Landscape proxy: {e}"))?;
        let slot = FStaticMaterial {
            name: "Landscape".into(),
            imported_name: "Landscape".into(),
            interface: proxy.material.clone(),
        };
        for tile in &proxy.components {
            let data = proxy.data(tile).map_err(|e| format!("Read grid: {e}"))?;
            let mesh = data
                .mesh(
                    proxy
                        .component_base(tile)
                        .map_err(|e| format!("Local grid: {e}"))?,
                    0,
                )
                .map_err(|e| format!("Build tile {}: {e}", tile.export))?;
            let pose = FTransform::identity();
            collision
                .procedural(
                    self.mesh.triangles.len(),
                    tile.export,
                    pose,
                    profiles.resolve("BlockAll"),
                    true,
                    &[(mesh.triangles.len(), true)],
                )
                .map_err(|e| format!("Heightfield collision: {e}"))?;
            self.append(
                (tile.export, "LandscapeComponent"),
                &mesh,
                std::slice::from_ref(&slot),
                &[],
                &[pose],
                &[],
            )
            .map_err(|e| format!("Terrain batch: {e}"))?;
        }
        Ok(proxy)
    }

    /// Allocate a distinct polygon group only when custom values differ within a component.
    fn allocate_groups(
        &mut self,
        (export, name): (i32, &str),
        source: &FMeshDescription,
        slots: &[FStaticMaterial],
        overrides: &[Option<String>],
        custom: &[f32],
    ) -> usize {
        let first = self.mesh.materials.len();
        // A raw mesh with no imported slots still owns polygon group zero.
        let implicit = [String::new()];
        let names = if source.materials.is_empty() && !source.triangles.is_empty() {
            implicit.as_slice()
        } else {
            source.materials.as_slice()
        };
        for (i, group) in names.iter().enumerate() {
            let slot = FStaticMaterial::slot_index(slots, group);
            if export > 0
                && let Some(index) = slot
            {
                self.component_slots
                    .entry((export, index))
                    .or_default()
                    .push(first + i);
            }
            let key = format!("{name}.{first}.{i}.{group}");
            let dynamic = slot.and_then(|index| {
                self.dynamic_materials
                    .as_ref()?
                    .get(name)?
                    .get(&index)
                    .copied()
            });
            self.dynamic_slots.push(dynamic);
            self.custom_rows.push(custom.to_vec());
            self.mesh.materials.push(key.clone());
            self.slots.push(FStaticMaterial {
                name: slot.map_or_else(|| group.clone(), |j| slots[j].name.clone()),
                imported_name: key,
                interface: slot.and_then(|j| slots[j].interface.clone()),
            });
            self.overrides
                .push(slot.and_then(|j| overrides.get(j).cloned().flatten()));
        }
        first
    }

    /// Preserve source triangle order while sharing groups across identical instance rows.
    pub(super) fn append(
        &mut self,
        (export, name): (i32, &str),
        source: &FMeshDescription,
        slots: &[FStaticMaterial],
        overrides: &[Option<String>],
        instances: &[FTransform],
        custom: &[f32],
    ) -> Result<(), String> {
        if instances.is_empty() {
            return Err("Empty component instance list".into());
        }
        if !custom.len().is_multiple_of(instances.len()) || custom.iter().any(|v| !v.is_finite()) {
            return Err(format!("Invalid custom float stream for {name}"));
        }
        if !source.colors.is_empty() && source.colors.len() != source.triangles.len() {
            return Err(format!("Invalid vertex color stream for {name}"));
        }
        let width = custom.len() / instances.len();
        let mut groups = BTreeMap::new();
        let faces = instances
            .len()
            .checked_mul(source.triangles.len())
            .ok_or("Instance triangle count overflow")?;
        self.mesh
            .triangles
            .try_reserve(faces)
            .map_err(|e| format!("Reserve {faces} faces: {e}"))?;
        for (index, &pose) in instances.iter().enumerate() {
            if pose.scale.iter().any(|v| v.abs() < 1e-8) {
                continue;
            }
            let row = &custom[index * width..(index + 1) * width];
            let key: Vec<_> = row.iter().map(|x| x.to_bits()).collect();
            let first = *groups.entry(key).or_insert_with(|| {
                self.allocate_groups((export, name), source, slots, overrides, row)
            });
            let base = self.mesh.positions.len();
            self.mesh.positions.extend(
                source
                    .positions
                    .iter()
                    .map(|p| pose.position(p.map(f64::from)).map(|v| v as f32)),
            );
            self.mesh
                .triangles
                .extend(source.triangles.iter().map(|face| face.map(|i| base + i)));
            if source.polygon_groups.is_empty() {
                self.mesh
                    .polygon_groups
                    .resize(self.mesh.triangles.len(), first);
            } else {
                self.mesh
                    .polygon_groups
                    .extend(source.polygon_groups.iter().map(|g| first + *g));
            }
            let count = source.triangles.len();
            let prior = self.mesh.triangles.len() - count;
            Self::channel(
                &mut self.mesh.normals,
                &FStaticMeshInstance::world_normals(&source.normals, pose),
                prior,
                count,
            );
            Self::channel(
                &mut self.mesh.tangents,
                &FStaticMeshInstance::world_tangents(&source.tangents, pose),
                prior,
                count,
            );
            Self::channel(&mut self.mesh.uv0, &source.uv0, prior, count);
            if !source.colors.is_empty() {
                self.mesh.colors.resize(prior, [[255; 4]; 3]);
                self.mesh.colors.extend_from_slice(&source.colors);
            } else if !self.mesh.colors.is_empty() {
                self.mesh.colors.resize(prior + count, [[255; 4]; 3]);
            }
            let streams = &mut self.mesh.extra_uvs;
            streams.resize_with(streams.len().max(source.extra_uvs.len()), Vec::new);
            for (index, stream) in streams.iter_mut().enumerate() {
                let values = source.extra_uvs.get(index).map_or(&[][..], Vec::as_slice);
                Self::channel(stream, values, prior, count);
            }
        }
        Ok(())
    }

    /// Keep corner attribute indices aligned when only some components provide a channel.
    fn channel<T: Default + Clone>(out: &mut Vec<T>, values: &[T], prior: usize, count: usize) {
        if values.is_empty() {
            if !out.is_empty() {
                out.resize(prior + count, T::default());
            }
        } else {
            out.resize(prior, T::default());
            out.extend_from_slice(values);
        }
    }
}
