use super::widget::FWidget;
use ue_core::config::{FConfigFile, FConfigStruct};
use ue_engine::FLevelViewportInfo;

const SECTION: &str = "/Script/UnrealEd.LevelEditorViewportSettings";
const FLAGS: [&str; 3] = ["GridEnabled", "RotGridEnabled", "SnapScaleEnabled"];
const INDICES: [&str; 3] = [
    "CurrentPosGridSize",
    "CurrentRotGridSize",
    "CurrentScalingGridSize",
];
const DIVISIONS: &str = "GridMode_DivisionsOf360";

pub struct ULevelEditorViewportSettings {
    pub sizes: [Vec<f32>; 4],
    pub indices: [usize; 3],
    pub enabled: [bool; 3],
    pub divided: bool,
    pub intervals: Vec<f32>,
    pub power_of_two: bool,
    pub linked_orthographic_viewports: bool,
    pub center_zoom_around_cursor: bool,
    pub mouse_scroll_camera_speed: i32,
    pub minimum_orthographic_zoom: f32,
    editor_views: std::collections::BTreeMap<String, Vec<Option<FLevelViewportInfo>>>,
}

impl Default for ULevelEditorViewportSettings {
    /// Supply the standard viewport choices when no engine config mount exists.
    fn default() -> Self {
        Self {
            sizes: [
                vec![1., 5., 10., 50., 100., 500., 1000., 5000., 10000.],
                vec![5., 10., 15., 30., 45., 60., 90., 120.],
                vec![10., 1., 0.5, 0.25, 0.125, 0.1, 0.0625, 0.03125],
                (4..=7)
                    .rev()
                    .map(|power| 360. / (1 << power) as f32)
                    .collect(),
            ],
            indices: [2, 1, 3],
            enabled: [true; 3],
            divided: false,
            intervals: vec![10., 5., 10., 5., 10., 5., 10., 5., 10.],
            power_of_two: false,
            linked_orthographic_viewports: false,
            center_zoom_around_cursor: true,
            mouse_scroll_camera_speed: 5,
            minimum_orthographic_zoom: 250.,
            editor_views: Default::default(),
        }
    }
}

impl ULevelEditorViewportSettings {
    /// Resolve editor camera state by the world's full soft object path.
    pub fn editor_views(
        &self,
        package: &str,
        object: &str,
    ) -> Option<&[Option<FLevelViewportInfo>]> {
        let path = format!("{package}.{object}").to_ascii_lowercase();
        self.editor_views.get(&path).map(Vec::as_slice)
    }

    /// Replace the viewport array as a unit when the user has a matching world entry.
    fn read_editor_views(&mut self, raw: &str) -> Result<(), String> {
        let entries =
            FConfigStruct::object_map(raw).map_err(|e| format!("Decode EditorViews: {e}"))?;
        self.editor_views.clear();
        for (path, world) in entries {
            let Some(info) = world.member("LevelViewportsInfo") else {
                continue;
            };
            let slots = FConfigStruct::array(info)
                .map_err(|e| format!("Read viewport slots on {path}: {e}"))?;
            let mut views = Vec::with_capacity(slots.len());
            for (index, slot) in slots.into_iter().enumerate() {
                let pose = Self::read_viewport(&slot)
                    .map_err(|e| format!("Read {path} viewport {index}: {e}"))?;
                views.push(pose);
            }
            self.editor_views.insert(path.to_ascii_lowercase(), views);
        }
        Ok(())
    }

    /// Decode omitted transform components using the serialized struct defaults.
    fn read_viewport(slot: &FConfigStruct<'_>) -> Result<Option<FLevelViewportInfo>, String> {
        let position = slot.member("CamPosition");
        let rotation = slot.member("CamRotation");
        if position.is_none() && rotation.is_none() {
            return Ok(None);
        }
        let vector = |field: Option<&str>, axes: [&str; 3]| -> Result<[f32; 3], String> {
            let mut values = [0.; 3];
            if let Some(raw) = field {
                let record =
                    FConfigStruct::parse(raw).map_err(|e| format!("Read camera tuple: {e}"))?;
                for (value, axis) in values.iter_mut().zip(axes) {
                    *value = record
                        .scalar(axis, 0.)
                        .map_err(|e| format!("Decode camera {axis}: {e}"))?;
                }
            }
            Ok(values)
        };
        Ok(Some(FLevelViewportInfo {
            cam_position: vector(position, ["X", "Y", "Z"])
                .map_err(|e| format!("Camera position: {e}"))?,
            cam_rotation: vector(rotation, ["Pitch", "Yaw", "Roll"])
                .map_err(|e| format!("Camera rotation: {e}"))?,
        }))
    }

    /// Convert one wheel notch to world units using the viewport camera speed table.
    pub fn dolly_distance(&self) -> f32 {
        let speed = [0.033, 0.1, 0.33, 1., 3., 8., 16., 32.];
        32. * speed[self.mouse_scroll_camera_speed.clamp(1, 8) as usize - 1]
    }

    /// Apply engine, project and user viewport overrides in increasing priority.
    pub fn from_layers(layers: &[FConfigFile]) -> Result<Self, String> {
        let mut result = Self::default();
        let mut power = false;
        for layer in layers {
            if let Some(raw) = layer.values(SECTION, "EditorViews").last() {
                result
                    .read_editor_views(raw)
                    .map_err(|e| format!("Read per-user level viewports: {e}"))?;
            }
            result.linked_orthographic_viewports = layer
                .get_bool(SECTION, "bUseLinkedOrthographicViewports")
                .unwrap_or(result.linked_orthographic_viewports);
            result.center_zoom_around_cursor = layer
                .get_bool(SECTION, "bCenterZoomAroundCursor")
                .unwrap_or(result.center_zoom_around_cursor);
            if let Some(value) = layer.values(SECTION, "MouseScrollCameraSpeed").last() {
                result.mouse_scroll_camera_speed = value
                    .parse()
                    .map_err(|e| format!("Invalid MouseScrollCameraSpeed={value}: {e}"))?;
            }
            if let Some(value) = layer.values(SECTION, "MinimumOrthographicZoom").last() {
                let zoom = value
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid MinimumOrthographicZoom={value}: {e}"))?;
                if !zoom.is_finite() {
                    return Err(format!("Non-finite MinimumOrthographicZoom={value}"));
                }
                result.minimum_orthographic_zoom = zoom.clamp(1., 1e25);
            }
            power = layer
                .get_bool(SECTION, "bUsePowerOf2SnapSize")
                .unwrap_or(power);
            if let Some(mode) = layer.values(SECTION, "CurrentRotGridMode").last() {
                result.divided = mode.eq_ignore_ascii_case(DIVISIONS);
            }
            for (i, key) in INDICES.iter().enumerate() {
                if let Some(value) = layer.values(SECTION, key).last() {
                    result.indices[i] = value
                        .parse::<i32>()
                        .map_err(|e| format!("Invalid {key}={value}: {e}"))?
                        .max(0) as usize;
                }
                result.enabled[i] = layer
                    .get_bool(SECTION, FLAGS[i])
                    .unwrap_or(result.enabled[i]);
            }
        }
        let position = if power {
            "Pow2GridSizes"
        } else {
            "DecimalGridSizes"
        };
        result.power_of_two = power;
        if power {
            result.intervals = vec![8.];
            result.sizes[0] = (0..14).map(|i| (1 << i) as f32).collect();
        }
        for (i, key) in [
            position,
            "CommonRotGridSizes",
            "ScalingGridSizes",
            "DivisionsOf360RotGridSizes",
            if power {
                "Pow2GridIntervals"
            } else {
                "DecimalGridIntervals"
            },
        ]
        .iter()
        .enumerate()
        {
            let mut values = Vec::new();
            for layer in layers {
                layer.apply_array(SECTION, key, &mut values);
            }
            if values.is_empty() {
                continue;
            }
            let mut sizes = Vec::with_capacity(values.len());
            for value in values {
                let size = value
                    .parse::<f32>()
                    .map_err(|e| format!("Invalid {key}={value}: {e}"))?;
                if !size.is_finite() || size <= 0. {
                    return Err(format!("Expected positive finite {key}, got {value}"));
                }
                sizes.push(size);
            }
            if i == 4 {
                result.intervals = sizes;
            } else {
                result.sizes[i] = sizes;
            }
        }
        for i in 0..3 {
            result.indices[i] = result.indices[i].min(result.sizes[result.list(i)].len() - 1);
        }
        Ok(result)
    }

    /// Use the final configured interval for any larger position grid index.
    pub fn interval(&self) -> f32 {
        self.intervals
            .get(self.indices[0])
            .or_else(|| self.intervals.last())
            .copied()
            .unwrap_or(1.)
    }

    /// Resolve the selected rotation family independently of its index.
    pub fn list(&self, axis: usize) -> usize {
        if axis == 1 && self.divided { 3 } else { axis }
    }

    /// Activate the selected interval and enable the corresponding snap mode.
    pub fn select(&mut self, list: usize, index: usize) {
        let Some(values) = self.sizes.get(list) else {
            return;
        };
        let axis = if list == 3 { 1 } else { list };
        if axis == 1 {
            self.divided = list == 3;
        }
        self.indices[axis] = index.min(values.len() - 1);
        self.enabled[axis] = true;
    }

    /// Propagate the active grids to the transform gizmo.
    pub(super) fn apply(&self, widget: &mut FWidget) {
        widget.increments = std::array::from_fn(|i| self.sizes[self.list(i)][self.indices[i]]);
        widget.snapping = self.enabled;
    }

    /// Persist the affected grid only, preserving unrelated settings and comments.
    pub fn write_grid(&self, axis: usize, file: &mut FConfigFile) -> Result<(), String> {
        let key = FLAGS
            .get(axis)
            .ok_or_else(|| format!("Invalid grid {axis}"))?;
        file.set_bool(SECTION, key, self.enabled[axis])
            .map_err(|e| format!("Set {key}: {e}"))?;
        file.set_string(SECTION, INDICES[axis], &self.indices[axis].to_string())
            .map_err(|e| format!("Set grid index: {e}"))?;
        if axis == 1 {
            file.set_string(
                SECTION,
                "CurrentRotGridMode",
                if self.divided {
                    DIVISIONS
                } else {
                    "GridMode_Common"
                },
            )
            .map_err(|e| format!("Set rotation mode: {e}"))?;
        }
        Ok(())
    }
}
