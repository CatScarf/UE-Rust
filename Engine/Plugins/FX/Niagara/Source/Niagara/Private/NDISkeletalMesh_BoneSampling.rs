/// Canonical function names exported by `NDISkeletalMesh_BoneSampling.cpp`.
pub const FN_GET_SKINNED_BONE_DATA: &str = "GetSkinnedBoneData";
pub const FN_GET_SKINNED_BONE_DATA_WS: &str = "GetSkinnedBoneDataWS";
pub const FN_GET_SKINNED_BONE_DATA_INTERP: &str = "GetSkinnedBoneDataInterpolated";
pub const FN_GET_SKINNED_BONE_DATA_WS_INTERP: &str = "GetSkinnedBoneDataWSInterpolated";
pub const FN_IS_VALID_BONE: &str = "IsValidBone";
pub const FN_RANDOM_BONE: &str = "RandomBone";
pub const FN_GET_BONE_COUNT: &str = "GetBoneCount";
pub const FN_GET_PARENT_BONE: &str = "GetParentBone";
pub const FN_RANDOM_FILTERED_BONE: &str = "RandomFilteredBone";
pub const FN_GET_FILTERED_BONE_COUNT: &str = "GetFilteredBoneCount";
pub const FN_GET_FILTERED_BONE_AT: &str = "GetFilteredBone";
pub const FN_RANDOM_UNFILTERED_BONE: &str = "RandomUnfilteredBone";
pub const FN_GET_UNFILTERED_BONE_COUNT: &str = "GetUnfilteredBoneCount";
pub const FN_GET_UNFILTERED_BONE_AT: &str = "GetUnfilteredBone";
pub const FN_GET_FILTERED_SOCKET_COUNT: &str = "GetFilteredSocketCount";
pub const FN_GET_FILTERED_SOCKET_TRANSFORM: &str = "GetFilteredSocketTransform";
pub const FN_GET_FILTERED_SOCKET_BONE_AT: &str = "GetFilteredSocket";

/// Single bone transform with parent index in skeleton component space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSkelMeshBoneTransform {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub parent_index: i32,
}

impl Default for FSkelMeshBoneTransform {
    /// Construct an identity root bone transform.
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            parent_index: -1,
        }
    }
}

/// Socket attached to a parent bone with a local offset transform.
#[derive(Clone, Debug, PartialEq)]
pub struct FSkelMeshSocketDescriptor {
    pub name: String,
    pub bone_index: i32,
    pub relative_position: [f32; 3],
    pub relative_rotation: [f32; 4],
    pub relative_scale: [f32; 3],
}

impl Default for FSkelMeshSocketDescriptor {
    /// Construct an identity socket bound to bone 0.
    fn default() -> Self {
        Self {
            name: String::new(),
            bone_index: 0,
            relative_position: [0.0; 3],
            relative_rotation: [0.0, 0.0, 0.0, 1.0],
            relative_scale: [1.0; 3],
        }
    }
}

/// Sampled bone pose and linear velocity returned by bone sampling queries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSkelMeshBoneSample {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub velocity: [f32; 3],
}

impl Default for FSkelMeshBoneSample {
    /// Construct an identity stationary bone sample.
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            velocity: [0.0; 3],
        }
    }
}

/// Skeleton bone and socket sampler matching `NDISkeletalMesh_BoneSampling.cpp`.
#[derive(Clone, Debug, Default)]
pub struct FSkeletalMeshBoneSampler {
    pub curr_bones: Vec<FSkelMeshBoneTransform>,
    pub prev_bones: Vec<FSkelMeshBoneTransform>,
    pub filtered_and_unfiltered_bones: Vec<i32>,
    pub num_filtered_bones: usize,
    pub num_unfiltered_bones: usize,
    pub excluded_bone_index: i32,
    pub filtered_sockets: Vec<FSkelMeshSocketDescriptor>,
    pub component_world_position: [f32; 3],
    pub component_world_rotation: [f32; 4],
    pub component_world_scale: [f32; 3],
}

impl FSkeletalMeshBoneSampler {
    /// Rebuild filtered and unfiltered bone partitions from the requested filter list.
    pub fn configure_filters(&mut self, filtered_bones: &[i32], excluded_bone_index: i32) {
        self.excluded_bone_index = excluded_bone_index;
        self.filtered_and_unfiltered_bones.clear();
        let total = self.curr_bones.len() as i32;

        for &b in filtered_bones {
            if b >= 0 && b < total && b != excluded_bone_index {
                self.filtered_and_unfiltered_bones.push(b);
            }
        }
        self.num_filtered_bones = self.filtered_and_unfiltered_bones.len();

        for b in 0..total {
            if b != excluded_bone_index
                && !self.filtered_and_unfiltered_bones[..self.num_filtered_bones].contains(&b)
            {
                self.filtered_and_unfiltered_bones.push(b);
            }
        }
        self.num_unfiltered_bones =
            self.filtered_and_unfiltered_bones.len() - self.num_filtered_bones;
    }

    /// Return whether `bone_index` is valid for this skeleton.
    pub fn is_valid_bone(&self, bone_index: i32) -> bool {
        bone_index >= 0 && (bone_index as usize) < self.curr_bones.len()
    }

    /// Return the total number of bones in the skeleton.
    pub fn get_bone_count(&self) -> i32 {
        self.curr_bones.len() as i32
    }

    /// Return the parent bone index for `bone_index`, or `-1` if root or invalid.
    pub fn get_parent_bone(&self, bone_index: i32) -> i32 {
        if !self.is_valid_bone(bone_index) {
            return -1;
        }
        self.curr_bones[bone_index as usize].parent_index
    }

    /// Pick a random bone index skipping `excluded_bone_index` using UE's exact remap.
    pub fn random_bone(&self, rand01: f32) -> i32 {
        let total = self.curr_bones.len() as i32;
        let max_idx = total - if self.excluded_bone_index >= 0 { 2 } else { 1 };
        if max_idx < 0 {
            return -1;
        }
        let sampled = ((rand01.clamp(0.0, 0.999_999_9) * (max_idx + 1) as f32) as i32).min(max_idx);
        if sampled != self.excluded_bone_index {
            sampled
        } else {
            sampled + 1
        }
    }

    /// Return the count of filtered bones.
    pub fn get_filtered_bone_count(&self) -> i32 {
        self.num_filtered_bones as i32
    }

    /// Return the filtered bone at clamped index `idx`, or `-1` when empty.
    pub fn get_filtered_bone_at(&self, idx: i32) -> i32 {
        if self.num_filtered_bones == 0 {
            return -1;
        }
        let clamped = idx.clamp(0, (self.num_filtered_bones - 1) as i32) as usize;
        self.filtered_and_unfiltered_bones[clamped]
    }

    /// Return the count of unfiltered bones.
    pub fn get_unfiltered_bone_count(&self) -> i32 {
        self.num_unfiltered_bones as i32
    }

    /// Return the unfiltered bone at clamped index `idx`, or `-1` when empty.
    pub fn get_unfiltered_bone_at(&self, idx: i32) -> i32 {
        if self.num_unfiltered_bones == 0 {
            return -1;
        }
        let clamped = idx.clamp(0, (self.num_unfiltered_bones - 1) as i32) as usize;
        self.filtered_and_unfiltered_bones[self.num_filtered_bones + clamped]
    }

    /// Return the count of filtered sockets.
    pub fn get_filtered_socket_count(&self) -> i32 {
        self.filtered_sockets.len() as i32
    }

    /// Return the parent bone index for the filtered socket at clamped index `idx`.
    pub fn get_filtered_socket_bone_at(&self, idx: i32) -> i32 {
        if self.filtered_sockets.is_empty() {
            return -1;
        }
        let clamped = idx.clamp(0, (self.filtered_sockets.len() - 1) as i32) as usize;
        self.filtered_sockets[clamped].bone_index
    }

    /// Return the combined count of filtered bones and filtered sockets.
    pub fn get_filtered_socket_or_bone_count(&self) -> i32 {
        (self.num_filtered_bones + self.filtered_sockets.len()) as i32
    }

    /// Return the bone index for either a filtered bone or a filtered socket slot.
    pub fn get_filtered_socket_or_bone_at(&self, idx: i32) -> i32 {
        let total = self.num_filtered_bones + self.filtered_sockets.len();
        if total == 0 {
            return -1;
        }
        let clamped = idx.clamp(0, (total - 1) as i32) as usize;
        if clamped < self.num_filtered_bones {
            self.filtered_and_unfiltered_bones[clamped]
        } else {
            self.filtered_sockets[clamped - self.num_filtered_bones].bone_index
        }
    }

    /// Compute the composed socket transform in component or world space.
    pub fn get_filtered_socket_transform(
        &self,
        socket_index: i32,
        b_apply_world_transform: bool,
    ) -> FSkelMeshBoneSample {
        if self.filtered_sockets.is_empty() {
            return FSkelMeshBoneSample::default();
        }
        let clamped = socket_index.clamp(0, (self.filtered_sockets.len() - 1) as i32) as usize;
        let sock = &self.filtered_sockets[clamped];
        let parent = self
            .curr_bones
            .get(sock.bone_index.max(0) as usize)
            .copied()
            .unwrap_or_default();
        let mut pos = add3(
            parent.position,
            quat_rotate(parent.rotation, mul3(sock.relative_position, parent.scale)),
        );
        let mut rot = quat_normalize(quat_mul(parent.rotation, sock.relative_rotation));
        let mut scale = mul3(parent.scale, sock.relative_scale);

        if b_apply_world_transform {
            pos = add3(
                self.component_world_position,
                quat_rotate(
                    self.component_world_rotation,
                    mul3(pos, self.component_world_scale),
                ),
            );
            rot = quat_normalize(quat_mul(self.component_world_rotation, rot));
            scale = mul3(self.component_world_scale, scale);
        }

        FSkelMeshBoneSample {
            position: pos,
            rotation: rot,
            scale,
            velocity: [0.0; 3],
        }
    }

    /// Evaluate interpolated bone pose and velocity in local or world space.
    pub fn get_skinned_bone_data_interpolated(
        &self,
        bone_index: i32,
        interp: f32,
        inv_delta_time: f32,
        b_world_space: bool,
    ) -> FSkelMeshBoneSample {
        if !self.is_valid_bone(bone_index) {
            return FSkelMeshBoneSample::default();
        }
        let idx = bone_index as usize;
        let curr = self.curr_bones[idx];
        let prev = self.prev_bones.get(idx).copied().unwrap_or(curr);
        let t = interp.clamp(0.0, 1.0);

        let mut pos = lerp3(prev.position, curr.position, t);
        let mut rot = quat_nlerp(prev.rotation, curr.rotation, t);
        let mut scale = lerp3(prev.scale, curr.scale, t);
        let mut vel = [
            (curr.position[0] - prev.position[0]) * inv_delta_time,
            (curr.position[1] - prev.position[1]) * inv_delta_time,
            (curr.position[2] - prev.position[2]) * inv_delta_time,
        ];

        if b_world_space {
            pos = add3(
                self.component_world_position,
                quat_rotate(
                    self.component_world_rotation,
                    mul3(pos, self.component_world_scale),
                ),
            );
            rot = quat_normalize(quat_mul(self.component_world_rotation, rot));
            scale = mul3(self.component_world_scale, scale);
            vel = quat_rotate(
                self.component_world_rotation,
                mul3(vel, self.component_world_scale),
            );
        }

        FSkelMeshBoneSample {
            position: pos,
            rotation: rot,
            scale,
            velocity: vel,
        }
    }
}

/// Add two 3D vectors component-wise.
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Multiply two 3D vectors component-wise.
fn mul3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

/// Linearly interpolate between two 3D vectors.
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Normalize a quaternion `(x, y, z, w)`.
fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-8 {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Multiply two quaternions `a * b`.
fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// Rotate a 3D vector by a unit quaternion `(x, y, z, w)`.
fn quat_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let t = [
        2.0 * (q[1] * v[2] - q[2] * v[1]),
        2.0 * (q[2] * v[0] - q[0] * v[2]),
        2.0 * (q[0] * v[1] - q[1] * v[0]),
    ];
    [
        v[0] + q[3] * t[0] + (q[1] * t[2] - q[2] * t[1]),
        v[1] + q[3] * t[1] + (q[2] * t[0] - q[0] * t[2]),
        v[2] + q[3] * t[2] + (q[0] * t[1] - q[1] * t[0]),
    ]
}

/// Shortest-path normalized linear interpolation between two quaternions.
fn quat_nlerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    quat_normalize([
        a[0] + (b[0] * sign - a[0]) * t,
        a[1] + (b[1] * sign - a[1]) * t,
        a[2] + (b[2] * sign - a[2]) * t,
        a[3] + (b[3] * sign - a[3]) * t,
    ])
}
