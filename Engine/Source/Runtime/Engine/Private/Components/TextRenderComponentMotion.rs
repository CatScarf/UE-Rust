use super::{FStaticMeshInstance, scene_proxy::FDisplacedMesh};
use crate::text_render::{FTextLayout, UTextRenderComponent};
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

pub(super) struct FTextSection {
    name: String,
    relative: FTransform,
    pub(super) group: usize,
    first: usize,
    layout: FTextLayout,
    live: Option<String>,
}

impl FTextSection {
    /// Associate one native font page with its component and material slot.
    pub(super) fn new(
        label: &UTextRenderComponent,
        group: usize,
        first: usize,
        layout: FTextLayout,
    ) -> Self {
        Self {
            name: label.name.clone(),
            relative: label.relative,
            group,
            first,
            layout,
            live: None,
        }
    }

    /// Identify actors with transient label geometry for the hardware upload pass.
    pub(super) fn changed(&self) -> bool {
        self.live.is_some()
    }

    /// Return the inherited label without allocating a replacement string.
    fn initial(&self) -> &str {
        self.layout.properties.text.as_deref().unwrap_or("Text")
    }

    /// Resolve a session override without dropping the original text on EndPlay.
    fn resolve<'a>(&'a self, values: &'a BTreeMap<String, String>) -> &'a str {
        values
            .get(&self.name)
            .map_or_else(|| self.initial(), String::as_str)
    }

    /// Read the current string bound to this page.
    fn current(&self) -> &str {
        self.live.as_deref().unwrap_or_else(|| self.initial())
    }
}

impl FStaticMeshInstance {
    /// Inspect the actual value used for world-space glyph layout.
    pub fn component_text(&self, name: &str) -> Option<&str> {
        self.labels
            .iter()
            .find(|label| label.name == name)
            .map(FTextSection::current)
    }

    /// Return world-space bounds for an individual text component across all font pages.
    pub fn text_bounds(&self, name: &str) -> Option<([f32; 3], [f32; 3])> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for label in self.labels.iter().filter(|p| p.name == name) {
            let section = self
                .sections
                .iter()
                .find(|s| s.polygon_group == label.group)?;
            for &index in section.triangles() {
                for point in self.render_faces()[index] {
                    for axis in 0..3 {
                        low[axis] = low[axis].min(point[axis]);
                        high[axis] = high[axis].max(point[axis]);
                    }
                }
            }
        }
        if low[0] > high[0] {
            return None;
        }
        Some((
            std::array::from_fn(|i| (low[i] + high[i]) * 0.5),
            std::array::from_fn(|i| high[i] - low[i]),
        ))
    }

    /// Replace the label suffix while keeping static triangle numbers and collision ranges intact.
    pub(crate) fn update_text(
        &mut self,
        parent: FTransform,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        for name in values.keys() {
            if self.component_text(name).is_none() {
                return Err(format!(
                    "No rendered text component {name} in {}",
                    self.package
                ));
            }
        }
        if self
            .labels
            .iter()
            .all(|label| label.resolve(values) == label.current())
        {
            return Ok(());
        }
        let first = self.labels.first().ok_or("Missing text ranges")?.first;
        let mut suffix = super::instance_data::FActorMesh::default();
        let mut spans = Vec::with_capacity(self.labels.len());
        for label in &self.labels {
            let text = label.resolve(values);
            let mut glyphs = label.layout.geometry(text);
            let start = suffix.mesh.triangles.len();
            if !glyphs.triangles.is_empty() {
                glyphs.materials.push(label.name.clone());
                suffix
                    .append((0, &label.name), &glyphs, &[], &[], &[label.relative], &[])
                    .map_err(|e| format!("Layout {}: {e}", label.name))?;
                suffix.mesh.polygon_groups[start..].fill(label.group);
            }
            let index = self
                .sections
                .iter()
                .position(|s| s.polygon_group == label.group)
                .ok_or_else(|| format!("No section for {}", label.name))?;
            let range = first + start..first + suffix.mesh.triangles.len();
            let live = (text != label.initial()).then(|| text.to_owned());
            spans.push((index, range, live));
        }
        let mesh = suffix.mesh;
        let points: Vec<_> = mesh
            .positions
            .iter()
            .map(|p| parent.position(p.map(f64::from)).map(|x| x as f32))
            .collect();
        if points.iter().flatten().any(|x| !x.is_finite()) {
            return Err("Invalid text vertex".into());
        }
        self.faces.truncate(first);
        self.faces
            .extend(mesh.triangles.iter().map(|tri| tri.map(|i| points[i])));
        self.local_normals.truncate(first);
        self.local_normals.extend_from_slice(&mesh.normals);
        self.local_tangents.truncate(first);
        self.local_tangents.extend_from_slice(&mesh.tangents);
        self.normals.truncate(first);
        self.normals
            .extend(Self::world_normals(&mesh.normals, parent));
        self.tangents.truncate(first);
        self.tangents
            .extend(Self::world_tangents(&mesh.tangents, parent));
        self.uv0.truncate(first);
        self.uv0.extend(mesh.uv0);
        self.groups.truncate(first);
        self.groups.extend(mesh.polygon_groups);
        for (label, (index, range, live)) in self.labels.iter_mut().zip(spans) {
            label.first = range.start;
            label.live = live;
            self.sections[index].set_text_range(range);
        }
        if let Some(motion) = &mut self.motion {
            motion.replace_labels(first, &self.faces, &self.normals, &self.tangents);
        }
        self.refresh_text_bounds()
            .map_err(|e| format!("Label geometry {}: {e}", self.package))
    }

    /// Invalidate cached acceleration structures and indexed buffers once per changed actor.
    fn refresh_text_bounds(&mut self) -> Result<(), String> {
        self.reference_pose = None;
        self.positions.take();
        self.packed.take();
        self.tree = geometry_core::TMeshAABBTree3::build(&self.faces);
        if let Some(root) = self.tree.nodes.first() {
            self.center = std::array::from_fn(|i| (root.min[i] + root.max[i]) * 0.5);
            self.size = std::array::from_fn(|i| root.max[i] - root.min[i]);
        } else {
            self.center = [0.; 3];
            self.size = [0.; 3];
        }
        self.displaced = FDisplacedMesh::build(
            &self.sections,
            &self.faces,
            &self.normals,
            &self.uv0,
            self.center,
            self.size,
            None,
        )
        .map_err(|e| format!("Text displacement: {e}"))?;
        if self.displaced.is_some() {
            for section in &mut self.sections {
                section.invalidate()
            }
        }
        self.position_revision = self.position_revision.wrapping_add(1);
        Ok(())
    }
}
