use crossbeam_queue::SegQueue;
use hashbrown::HashSet;

use crate::niagara_data_channel::ETickingGroup;

/// Split-screen layout modes matching UE `ESplitScreenType::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ESplitScreenType {
    #[default]
    None = 0,
    TwoPlayerHorizontal = 1,
    TwoPlayerVertical = 2,
    ThreePlayerFavorTop = 3,
    ThreePlayerFavorBottom = 4,
    ThreePlayerVertical = 5,
    ThreePlayerHorizontal = 6,
    FourPlayerGrid = 7,
    FourPlayerVertical = 8,
    FourPlayerHorizontal = 9,
}

/// Persistent particle identifier `(index, acquire_tag)` matching `FNiagaraID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FCameraParticleId {
    pub index: i32,
    pub acquire_tag: i32,
}

/// Distance-sorting record queued from CPU simulation (`FDistanceData`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FDistanceData {
    pub particle_id: FCameraParticleId,
    pub distance_squared: f64,
}

/// Evaluated camera basis and viewport properties (`GetCameraProperties`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FCameraProperties {
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub up: [f32; 3],
    pub right: [f32; 3],
    pub viewport_size: [f32; 2],
    pub near_clip_plane: f32,
}

/// Per-instance camera state and MPSC distance sort queue (`FCameraDataInterface_InstanceData`).
pub struct FCameraDataInterfaceInstanceData {
    pub camera_location: [f32; 3],
    pub camera_rotation_deg: [f32; 3],
    pub camera_fov: f32,
    pub viewport_size_x: f32,
    pub viewport_size_y: f32,
    pub near_clip_plane: f32,
    pub splitscreen_mode: ESplitScreenType,
    distance_sort_queue: SegQueue<FDistanceData>,
    particles_sorted_by_distance: Vec<FDistanceData>,
}

impl Default for FCameraDataInterfaceInstanceData {
    /// Construct default origin camera instance data.
    fn default() -> Self {
        Self {
            camera_location: [0.0; 3],
            camera_rotation_deg: [0.0; 3],
            camera_fov: 90.0,
            viewport_size_x: 1920.0,
            viewport_size_y: 1080.0,
            near_clip_plane: 10.0,
            splitscreen_mode: ESplitScreenType::None,
            distance_sort_queue: SegQueue::new(),
            particles_sorted_by_distance: Vec::new(),
        }
    }
}

impl FCameraDataInterfaceInstanceData {
    /// Enqueue particle squared distances from the current camera location.
    pub fn calculate_particle_distances(&self, ids: &[FCameraParticleId], positions: &[[f32; 3]]) {
        let count = ids.len().min(positions.len());
        let cam = self.camera_location;
        for i in 0..count {
            let dx = f64::from(positions[i][0] - cam[0]);
            let dy = f64::from(positions[i][1] - cam[1]);
            let dz = f64::from(positions[i][2] - cam[2]);
            self.distance_sort_queue.push(FDistanceData {
                particle_id: ids[i],
                distance_squared: dx * dx + dy * dy + dz * dz,
            });
        }
    }

    /// Drain queued distance entries and sort ascending by `distance_squared`.
    pub fn per_instance_tick(&mut self) {
        self.particles_sorted_by_distance.clear();
        while let Some(entry) = self.distance_sort_queue.pop() {
            self.particles_sorted_by_distance.push(entry);
        }
        self.particles_sorted_by_distance
            .sort_by(|a, b| a.distance_squared.total_cmp(&b.distance_squared));
    }

    /// Return a boolean mask identifying which `particle_ids` are among the closest `count` particles.
    pub fn get_closest_particles(
        &self,
        particle_ids: &[FCameraParticleId],
        count: usize,
    ) -> Vec<bool> {
        if count == 0 || self.particles_sorted_by_distance.is_empty() {
            return vec![false; particle_ids.len()];
        }
        let take = count.min(self.particles_sorted_by_distance.len());
        let closest: HashSet<FCameraParticleId> = self.particles_sorted_by_distance[..take]
            .iter()
            .map(|d| d.particle_id)
            .collect();
        particle_ids.iter().map(|id| closest.contains(id)).collect()
    }

    /// Compute Unreal-convention camera basis vectors `(Forward, Right, Up)` from `[pitch, yaw, roll]`.
    pub fn get_camera_properties(&self) -> FCameraProperties {
        let (sp, cp) = self.camera_rotation_deg[0].to_radians().sin_cos();
        let (sy, cy) = self.camera_rotation_deg[1].to_radians().sin_cos();
        let (sr, cr) = self.camera_rotation_deg[2].to_radians().sin_cos();

        let forward = [cp * cy, cp * sy, sp];
        let right = [sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, -sr * cp];
        let up = [-(cr * sp * cy + sr * sy), cy * sr - cr * sp * sy, cr * cp];

        FCameraProperties {
            position: self.camera_location,
            forward,
            up,
            right,
            viewport_size: [self.viewport_size_x, self.viewport_size_y],
            near_clip_plane: self.near_clip_plane,
        }
    }

    /// Return the sorted distance list produced by the most recent tick.
    pub fn sorted_particles(&self) -> &[FDistanceData] {
        &self.particles_sorted_by_distance
    }
}

/// Camera query Niagara data interface matching UE `UNiagaraDataInterfaceCamera`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceCamera {
    pub player_controller_index: i32,
    pub b_require_current_frame_data: bool,
}

impl Default for UNiagaraDataInterfaceCamera {
    /// Construct default camera data interface targeting player 0 with current-frame sync.
    fn default() -> Self {
        Self {
            player_controller_index: 0,
            b_require_current_frame_data: true,
        }
    }
}

impl UNiagaraDataInterfaceCamera {
    /// Compute the required tick group matching `UNiagaraDataInterfaceCamera::CalculateTickGroup`.
    pub fn calculate_tick_group(&self, b_used_with_cpu_script: bool) -> ETickingGroup {
        if b_used_with_cpu_script && self.b_require_current_frame_data {
            ETickingGroup::PostUpdateWork
        } else {
            ETickingGroup::PrePhysics
        }
    }
}
