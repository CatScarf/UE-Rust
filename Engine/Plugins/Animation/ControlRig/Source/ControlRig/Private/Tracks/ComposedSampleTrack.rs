use crate::sample_track::FSampleTrack;
use crate::sample_track_base::{ESampleTrackType, FSampleTrackIndex};
use ue_core::transform::{FQuat, FTransform};

/// Composed transform sample track splitting Location, Rotation, and Scale into three child tracks.
#[derive(Debug, Default, Clone)]
pub struct FComposedTransformSampleTrack {
    pub name: String,
    pub location_track: FSampleTrack<[f32; 3]>,
    pub rotation_track: FSampleTrack<[f32; 4]>,
    pub scale_track: FSampleTrack<[f32; 3]>,
}

impl FComposedTransformSampleTrack {
    /// Construct a composed transform track with child Location, Rotation, and Scale tracks.
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let loc_name = format!("{name}.{}", Self::child_track_name_suffix(0));
        let rot_name = format!("{name}.{}", Self::child_track_name_suffix(1));
        let scl_name = format!("{name}.{}", Self::child_track_name_suffix(2));
        Self {
            name,
            location_track: FSampleTrack::new(loc_name),
            rotation_track: FSampleTrack::new(rot_name),
            scale_track: FSampleTrack::new(scl_name),
        }
    }

    /// Return the three UE 6 child track types for FComposedSampleTrack<FTransform3f>.
    pub fn child_track_types() -> [ESampleTrackType; 3] {
        [
            ESampleTrackType::Vector3f,
            ESampleTrackType::Quatf,
            ESampleTrackType::Vector3f,
        ]
    }

    /// Return the UE 6 child track suffix ("Location", "Rotation", "Scale").
    pub fn child_track_name_suffix(child_index: usize) -> &'static str {
        match child_index {
            0 => "Location",
            1 => "Rotation",
            2 => "Scale",
            _ => "Child",
        }
    }

    /// Record a transform sample across all three child tracks with tolerance deduplication.
    pub fn add_sample(&mut self, value: &FTransform, tolerance: f32) {
        let loc = [
            value.translation[0] as f32,
            value.translation[1] as f32,
            value.translation[2] as f32,
        ];
        let rot = [
            value.rotation.0[0] as f32,
            value.rotation.0[1] as f32,
            value.rotation.0[2] as f32,
            value.rotation.0[3] as f32,
        ];
        let scl = [
            value.scale[0] as f32,
            value.scale[1] as f32,
            value.scale[2] as f32,
        ];
        self.location_track.add_sample(loc, tolerance);
        self.rotation_track.add_sample(rot, tolerance);
        self.scale_track.add_sample(scl, tolerance);
    }

    /// Reconstruct the FTransform at `time_index` from the three child tracks.
    pub fn value_at_time_index(
        &self,
        time_index: i32,
        cursor: &mut FSampleTrackIndex,
    ) -> FTransform {
        let loc = self
            .location_track
            .value_at_time_index(time_index, cursor)
            .unwrap_or([0.0; 3]);
        let rot = self
            .rotation_track
            .value_at_time_index(time_index, cursor)
            .unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let scl = self
            .scale_track
            .value_at_time_index(time_index, cursor)
            .unwrap_or([1.0; 3]);
        FTransform {
            translation: [f64::from(loc[0]), f64::from(loc[1]), f64::from(loc[2])],
            rotation: FQuat([
                f64::from(rot[0]),
                f64::from(rot[1]),
                f64::from(rot[2]),
                f64::from(rot[3]),
            ]),
            scale: [f64::from(scl[0]), f64::from(scl[1]), f64::from(scl[2])],
        }
    }

    /// Return true when all three child tracks match another composed transform track.
    pub fn is_identical(&self, other: &Self, tolerance: f32) -> bool {
        self.location_track
            .is_identical(&other.location_track, tolerance)
            && self
                .rotation_track
                .is_identical(&other.rotation_track, tolerance)
            && self.scale_track.is_identical(&other.scale_track, tolerance)
    }
}
