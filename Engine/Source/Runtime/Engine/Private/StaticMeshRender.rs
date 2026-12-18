pub struct FFallbackTriangle {
    pub face: Triangle,
    pub normals: Triangle,
    pub uv0: Option<[[f32; 2]; 3]>,
    pub instance: Option<usize>,
}

use super::{FMaterialResource, FStaticMaterial, FStaticMeshInstance, Triangle};
use std::sync::OnceLock;

#[derive(Clone)]
pub struct FMaterialBinding {
    pub interface: Option<String>,
    pub overridden: bool,
    pub material: Option<String>,
    pub surface: Option<Result<FMaterialResource, String>>,
}

pub struct FStaticMeshSection {
    pub polygon_group: usize,
    pub dynamic_material: Option<i32>,
    pub(crate) custom_depth_stencil: Option<u8>,
    pub(crate) receives_decals: bool,
    pub(crate) world_transform: Option<ue_core::transform::FTransform>,
    pub material_index: Option<usize>,
    pub material: Option<String>,
    pub surface: Option<Result<FMaterialResource, String>>,
    triangles: Vec<usize>,
    tree: OnceLock<geometry_core::TMeshAABBTree3>,
    packed: OnceLock<render_core::FShaderParameters>,
}

impl FStaticMeshSection {
    /// Replace the contiguous glyph range allocated for one atlas page.
    pub(super) fn set_text_range(&mut self, range: std::ops::Range<usize>) {
        self.triangles.clear();
        self.triangles.extend(range);
        self.invalidate();
    }

    /// Expose source triangle identities without renumbering hit proxies or collision geometry.
    pub fn triangles(&self) -> &[usize] {
        &self.triangles
    }

    /// Build a traversal hierarchy on demand for a section that needs separate shading.
    fn tree(&self, faces: &[Triangle]) -> &geometry_core::TMeshAABBTree3 {
        self.tree.get_or_init(|| {
            let subset: Vec<_> = self.triangles.iter().map(|&i| faces[i]).collect();
            let mut tree = geometry_core::TMeshAABBTree3::build(&subset);
            for index in &mut tree.triangles {
                *index = self.triangles[*index];
            }
            tree
        })
    }

    /// Invalidate world-space section data after an actor transform.
    pub(super) fn invalidate(&mut self) {
        self.packed.take();
        self.tree.take();
    }
}

#[derive(Clone, Copy)]
pub struct FStaticMeshBatch<'a> {
    pub mesh: &'a FStaticMeshInstance,
    section: Option<&'a FStaticMeshSection>,
}

impl<'a> FStaticMeshBatch<'a> {
    /// Match a sorted material section to the source component that owns its triangles.
    pub fn uses_nanite(self) -> bool {
        let ranges = &self.mesh.nanite_ranges;
        if ranges.is_empty() || self.mesh.is_displaced() {
            return false;
        }
        let mut triangles = self.triangles();
        let Some(first) = triangles.next() else {
            return false;
        };
        let last = triangles.next_back().unwrap_or(first);
        let index = ranges.partition_point(|r| r.end <= first);
        ranges
            .get(index)
            .is_some_and(|r| r.start <= first && r.end > last)
    }

    /// Find a font page even when a single-section primitive bypasses the section array.
    fn text_page(self) -> Option<&'a super::text_motion::FTextSection> {
        let group = match self.section {
            Some(section) => section.polygon_group,
            None if self.mesh.sections.len() == 1 => self.mesh.sections.first()?.polygon_group,
            None => return None,
        };
        self.mesh.labels.iter().find(|label| label.group == group)
    }

    /// Resolve indexed local geometry for a font page outside the mesh card owner range.
    pub fn text_ray_geometry(
        self,
    ) -> Option<(
        usize,
        &'a super::FPositionVertexBuffer,
        ue_core::transform::FTransform,
    )> {
        self.text_page().map(|label| label.ray_geometry())
    }

    /// Resolve the component shadow policy for a dynamic text batch.
    pub fn text_ray_shadow(self) -> Option<bool> {
        self.text_page().map(|label| label.casts_shadow())
    }

    /// Resolve component bounds only for an intact source interval.
    pub fn ray_tracing_bounds(
        self,
    ) -> Option<(
        crate::primitive_scene_proxy::FPrimitiveSceneProxy,
        ue_core::box_sphere_bounds::FBoxSphereBounds,
    )> {
        if let Some(page) = self.text_page() {
            return Some(page.trace_bounds());
        }
        if self.mesh.is_displaced() || self.is_transient() {
            return None;
        }
        let mut triangles = self.triangles();
        let first = triangles.next()?;
        let last = triangles.next_back().unwrap_or(first);
        self.mesh.component_trace_bounds(first, last)
    }

    /// Report whether this section allows deferred decal projection.
    pub fn receives_decals(self) -> bool {
        self.section
            .map_or(self.mesh.receives_decals, |s| s.receives_decals)
    }

    /// Return the stencil write value when this section participates in CustomDepth.
    pub fn custom_depth_stencil(self) -> Option<u8> {
        self.section
            .and_then(|s| s.custom_depth_stencil)
            .or(self.mesh.custom_depth_stencil)
    }

    /// Return this section's world transform even inside a merged multi-component actor.
    pub fn world_transform(self) -> ue_core::transform::FTransform {
        self.section
            .and_then(|s| s.world_transform)
            .unwrap_or(self.mesh.transform)
    }

    /// Report whether this section's displacement changes dynamically per frame or camera view.
    pub fn has_dynamic_displacement(self) -> bool {
        self.resource()
            .and_then(|r| r.program.as_ref())
            .and_then(|p| p.vertex_shader.as_ref())
            .is_some_and(|s| s.uses_cpu_dynamic_evaluation())
    }

    /// Return the static object center and bounding radius when displacement runs in the GPU VS.
    pub fn wpo_bounds(self) -> Option<([f32; 3], f32)> {
        let shader = self.resource()?.program.as_ref()?.vertex_shader.as_ref()?;
        shader.uses_gpu_vertex_shader().then(|| {
            let [sx, sy, sz] = self.mesh.size;
            (self.mesh.center, 0.5 * sx.hypot(sy).hypot(sz))
        })
    }

    /// Return only the time sources used by this section's live displacement expressions.
    pub fn vertex_time_key(self, clock: [f32; 2]) -> Option<[u32; 2]> {
        self.resource()?
            .program
            .as_ref()?
            .vertex_shader
            .as_ref()?
            .time_key(clock)
    }

    /// Return time and pose keys used by this section's live displacement expressions.
    pub fn vertex_view_key(
        self,
        clock: [f32; 2],
        camera_origin: [f32; 3],
        view_axes: [[f32; 3]; 3],
    ) -> Option<[u32; 2]> {
        self.resource()?
            .program
            .as_ref()?
            .vertex_shader
            .as_ref()?
            .view_key(clock, camera_origin, view_axes)
    }

    /// Bind an animated section without changing the asset's static collision geometry.
    pub fn dynamic_vertices(
        self,
        camera_origin: [f32; 3],
        view_axes: [[f32; 3]; 3],
        clock: [f32; 2],
    ) -> Option<super::scene_proxy::FDynamicMeshVertexFactory<'a>> {
        let shader = self
            .resource()?
            .program
            .as_ref()?
            .vertex_shader
            .as_deref()?;
        shader.uses_cpu_dynamic_evaluation().then_some(())?;
        Some(super::scene_proxy::FDynamicMeshVertexFactory::new(
            shader,
            (self.mesh.center, self.mesh.size, self.mesh.local_bounds),
            self.mesh.transform,
            camera_origin,
            view_axes,
            clock,
        ))
    }

    /// Bind time- or view-dependent CustomizedUVs channels without mutating resident mesh UVs.
    pub fn dynamic_customized_uvs(
        self,
        camera_origin: [f32; 3],
        view_axes: [[f32; 3]; 3],
        clock: [f32; 2],
    ) -> Vec<(u8, super::scene_proxy::FDynamicMeshVertexFactory<'a>)> {
        let Some(program) = self.resource().and_then(|r| r.program.as_ref()) else {
            return Vec::new();
        };
        program
            .customized_uvs
            .iter()
            .filter(|(_, s)| s.is_dynamic() || s.view_dependent())
            .map(|(channel, s)| {
                (
                    *channel,
                    super::scene_proxy::FDynamicMeshVertexFactory::new(
                        s,
                        (self.mesh.center, self.mesh.size, self.mesh.local_bounds),
                        self.mesh.transform,
                        camera_origin,
                        view_axes,
                        clock,
                    ),
                )
            })
            .collect()
    }

    /// Separate changing materials and labels from stationary surfaces sharing an actor.
    pub fn is_transient(self) -> bool {
        if self.mesh.motion.is_some() || self.has_dynamic_displacement() {
            return true;
        }
        if self.mesh.is_displaced() || self.section.is_none() {
            return self.mesh.has_component_motion();
        }
        self.mesh.labels.iter().any(|label| {
            label.changed() && self.section.is_some_and(|s| s.polygon_group == label.group)
        })
    }

    /// A component animation can return to the original resident data without re-uploading it.
    pub fn resident_revision(self) -> u64 {
        self.mesh.resident_revision
    }

    /// Select the bound section material or the shared single-surface fast path.
    pub fn resource(self) -> Option<&'a FMaterialResource> {
        match self.section {
            Some(section) => section.surface.as_ref()?.as_ref().ok(),
            None => self.mesh.resource(),
        }
    }

    /// Separate participating media from opaque, translucent and shadow mesh passes.
    pub fn is_volume(self) -> bool {
        self.resource()
            .and_then(|r| r.program.as_deref())
            .is_some_and(|p| p.volume_domain)
    }

    /// Keep empty atlas pages addressable even when no triangles are currently visible.
    pub fn is_empty(self) -> bool {
        self.section
            .map_or_else(|| self.mesh.faces.is_empty(), |s| s.triangles.is_empty())
    }

    /// Retain the original instance boundaries when a section spans multiple components.
    pub fn visit_card_instances(self, visit: impl FnMut(usize)) {
        self.mesh
            .visit_card_ranges(self.section.map(FStaticMeshSection::triangles), visit);
    }

    /// Visit only the source indices assigned to this batch in the original corner order.
    pub fn triangles(self) -> impl ExactSizeIterator<Item = usize> + DoubleEndedIterator + 'a {
        let indices = self.section.map(|s| s.triangles());
        let count = indices.map_or(self.mesh.faces.len(), <[usize]>::len);
        (0..count).map(move |i| indices.map_or(i, |list| list[i]))
    }

    /// Bound one material by its own transformed hierarchy, including displaced vertices.
    pub fn bounds(self) -> Option<([f32; 3], [f32; 3])> {
        let Some(section) = self.section else {
            return self.mesh.is_displaced().then(|| self.mesh.render_bounds());
        };
        let tree = section.tree(self.mesh.render_faces());
        let root = tree.nodes.first()?;
        let center = std::array::from_fn(|i| 0.5 * root.min[i] + 0.5 * root.max[i]);
        let extent = std::array::from_fn(|i| {
            let pad = 0.001 + root.min[i].abs().max(root.max[i].abs()) * f32::EPSILON * 4.;
            2. * ((root.max[i] - center[i]).max(center[i] - root.min[i]) + pad)
        });
        Some((center, extent))
    }

    /// Expose simplified Nanite fallback geometry when no dynamic displacement is active.
    fn fallback(self) -> Option<(&'a super::nanite_data::FStaticMeshFallback, Option<usize>)> {
        (!self.mesh.is_displaced() && self.text_page().is_none())
            .then_some(self.mesh.fallback.as_deref())
            .flatten()
            .map(|fb| (fb, self.section.map(|s| s.polygon_group)))
    }

    /// Count simplified Nanite fallback triangles assigned to this batch.
    pub fn fallback_count(self) -> usize {
        self.fallback()
            .map_or(0, |(fb, group)| fb.face_count(group))
    }

    /// Read one transformed fallback triangle with normals, UVs, and card instance owner.
    pub fn fallback_triangle(self, slot: usize) -> Option<FFallbackTriangle> {
        let (fb, group) = self.fallback()?;
        let face = fb.face_index(group, slot);
        Some(FFallbackTriangle {
            face: *fb.faces.get(face)?,
            normals: *fb.normals.get(face)?,
            uv0: fb.uv0.get(face).copied(),
            instance: fb.card_instance(face, !self.mesh.card_build.is_empty()),
        })
    }

    /// Count exactly the hierarchy rows and triangle rows submitted for this material.
    pub fn layout(self) -> (usize, usize) {
        if let Some((fb, group)) = self.fallback() {
            return fb.layout(self.mesh.ray_tracing_layout().1, group);
        }
        let Some(section) = self.section else {
            return self.mesh.ray_tracing_layout();
        };
        let stride = self.mesh.ray_tracing_layout().1;
        (
            section.tree(self.mesh.render_faces()).nodes.len() * 2
                + section.triangles.len() * stride,
            stride,
        )
    }

    /// Return the source triangle index for each leaf in hardware binding order.
    pub fn ray_tracing_face_order(self) -> &'a [usize] {
        if let Some((fb, group)) = self.fallback() {
            return fb.face_order(group);
        }
        let tree = match self.section {
            Some(section) => section.tree(self.mesh.render_faces()),
            None => self.mesh.render_tree(),
        };
        &tree.triangles
    }

    /// Share one packed source per material and transform across views.
    pub fn geometry(self) -> &'a render_core::FShaderParameters {
        if let Some((fb, group)) = self.fallback() {
            return fb.geometry(
                self.mesh,
                self.mesh.ray_tracing_layout().1,
                !self.mesh.card_build.is_empty(),
                group,
            );
        }
        let Some(section) = self.section else {
            return self.mesh.ray_tracing_geometry();
        };
        section
            .packed
            .get_or_init(|| self.mesh.pack_tree(section.tree(self.mesh.render_faces())))
    }
}

impl FStaticMeshInstance {
    /// Resolve imported names first, then overrides and the configured default surface.
    pub fn bind_sections(
        &mut self,
        slots: &[FStaticMaterial],
        overrides: &[Option<String>],
        default_surface: Option<&str>,
        mut load: impl FnMut(&str) -> Result<FMaterialResource, String>,
    ) -> Result<(), String> {
        self.bind_instance_sections(slots, overrides, default_surface, &[], |_, _, path, _| {
            load(path)
        })
        .map_err(|e| format!("Bind material sections: {e}"))
    }

    /// Specialize each section against the custom data of its source instance group.
    pub(super) fn bind_instance_sections(
        &mut self,
        slots: &[FStaticMaterial],
        overrides: &[Option<String>],
        default_surface: Option<&str>,
        custom: &[Vec<f32>],
        mut load: impl FnMut(usize, Option<usize>, &str, &[f32]) -> Result<FMaterialResource, String>,
    ) -> Result<(), String> {
        let mut resolved = slots.to_vec();
        for (slot, replacement) in resolved.iter_mut().zip(overrides) {
            if let Some(path) = replacement {
                slot.interface = Some(path.clone())
            }
        }
        let mut sections = Vec::new();
        let mut by_group = std::collections::BTreeMap::<usize, Vec<usize>>::new();
        for i in 0..self.faces.len() {
            let group = self.groups.get(i).copied().unwrap_or(0);
            if group >= self.slots.len().max(1) {
                return Err(format!("Triangle {i} has unknown group {group}"));
            }
            by_group.entry(group).or_default().push(i);
        }
        for page in &self.labels {
            by_group.entry(page.group).or_default();
        }
        for (polygon_group, triangles) in by_group {
            let name = self.slots.get(polygon_group).map_or("", String::as_str);
            let material_index = FStaticMaterial::slot_index(&resolved, name);
            let material = material_index
                .and_then(|i| resolved[i].interface.as_deref())
                .or(default_surface);
            let surface = material.map(|path| {
                load(
                    polygon_group,
                    material_index,
                    path,
                    custom.get(polygon_group).map_or(&[][..], Vec::as_slice),
                )
                .map_err(|e| format!("Section {polygon_group} material {path}: {e}"))
            });
            sections.push(FStaticMeshSection {
                dynamic_material: None,
                custom_depth_stencil: None,
                receives_decals: true,
                world_transform: None,
                polygon_group,
                material_index,
                material: material.map(str::to_owned),
                surface,
                triangles,
                tree: OnceLock::new(),
                packed: OnceLock::new(),
            });
        }
        if sections.is_empty() {
            return Err("Cannot bind an empty static mesh".into());
        }
        self.prepare_displacement(&sections, None)
            .map_err(|e| format!("Bind displaced mesh: {e}"))?;
        self.defaults = slots.iter().map(|s| s.interface.clone()).collect();
        self.overridden = (0..slots.len())
            .map(|i| overrides.get(i).is_some_and(Option::is_some))
            .collect();
        self.static_materials = resolved;
        self.sections = sections;
        if let Some(mut fb) = self.fallback.take() {
            fb.bind_sections(&self.sections);
            self.fallback = Some(fb);
        }
        self.update_shared_material();
        Ok(())
    }

    /// Collapse compatible sections without rebuilding positions or traversal structures.
    pub(super) fn update_shared_material(&mut self) {
        let sections = &self.sections;
        let Some(first) = sections.first() else {
            return;
        };
        let program = |s: &FStaticMeshSection| {
            s.surface
                .as_ref()?
                .as_ref()
                .ok()?
                .program
                .as_ref()
                .map(std::sync::Arc::as_ptr)
        };
        let shared = sections
            .iter()
            .all(|s| s.material == first.material && program(s) == program(first));
        if shared {
            self.material = first.material.clone();
            self.surface = first.surface.clone();
        } else {
            self.material = None;
            self.surface = None;
        }
    }

    /// Resolve a source triangle through ordered polygon groups even after draw merging.
    pub fn material_index(&self, triangle: usize) -> Option<usize> {
        self.faces.get(triangle)?;
        let group = self.groups.get(triangle).copied().unwrap_or(0);
        let section = self
            .sections
            .binary_search_by_key(&group, |s| s.polygon_group)
            .ok()?;
        self.sections[section].material_index
    }

    /// Return the mesh asset interface independently of the component override.
    pub fn default_material(&self, index: usize) -> Option<&str> {
        self.defaults.get(index)?.as_deref()
    }

    /// Keep an explicit override distinguishable from an inherited material of the same name.
    pub fn is_overridden(&self, index: usize) -> bool {
        self.overridden.get(index).copied().unwrap_or(false)
    }

    /// Capture one live slot for undo, retaining any unsupported-material diagnostic.
    pub fn binding(&self, index: usize) -> Option<FMaterialBinding> {
        let slot = self.static_materials.get(index)?;
        let section = self
            .sections
            .iter()
            .find(|s| s.material_index == Some(index));
        Some(FMaterialBinding {
            interface: slot.interface.clone(),
            overridden: self.is_overridden(index),
            material: section.and_then(|s| s.material.clone()),
            surface: section.and_then(|s| s.surface.clone()),
        })
    }

    /// Update every polygon group mapped to a slot and leave unrelated geometry intact.
    pub fn set_material(&mut self, index: usize, value: &FMaterialBinding) -> Result<(), String> {
        if index >= self.static_materials.len() || index >= self.overridden.len() {
            return Err(format!("{} has no material slot {index}", self.package));
        }
        let surface = value.surface.as_ref().and_then(|r| r.as_ref().ok());
        let next = super::scene_proxy::FDisplacedMesh::build(
            super::scene_proxy::FDisplacementSource {
                sections: &self.sections,
                faces: &self.faces,
                normals: &self.normals,
                tangents: &self.tangents,
                uv: &self.uv0,
                extra_uvs: &self.extra_uvs,
                colors: &self.vertex_colors,
                center: self.center,
                size: self.size,
                local_bounds: self.local_bounds,
                transform: self.transform,
            },
            Some((index, surface)),
        )
        .map_err(|e| format!("Rebind vertex shader at {index}: {e}"))?;
        self.install_displacement(next);
        let (Some(slot), Some(overridden)) = (
            self.static_materials.get_mut(index),
            self.overridden.get_mut(index),
        ) else {
            return Err(format!("{} has no material slot {index}", self.package));
        };
        slot.interface.clone_from(&value.interface);
        *overridden = value.overridden;
        for section in self
            .sections
            .iter_mut()
            .filter(|s| s.material_index == Some(index))
        {
            if section.material != value.material {
                section.dynamic_material = None;
            }
            section.material.clone_from(&value.material);
            section.surface.clone_from(&value.surface);
        }
        self.update_shared_material();
        self.invalidate_lumen_surface_cache();
        Ok(())
    }

    /// Keep material boundaries available to the inspector even when a draw can be shared.
    pub fn sections(&self) -> &[FStaticMeshSection] {
        &self.sections
    }

    /// Reuse the actor-wide acceleration structure for overrides or a shared surface.
    pub fn batches(
        &self,
        override_material: bool,
    ) -> impl ExactSizeIterator<Item = FStaticMeshBatch<'_>> + Clone {
        let split = !override_material
            && self.sections.len() > 1
            && self.material.is_none()
            && self.surface.is_none();
        let count = if split { self.sections.len() } else { 1 };
        (0..count).map(move |i| FStaticMeshBatch {
            mesh: self,
            section: split.then(|| &self.sections[i]),
        })
    }
}
