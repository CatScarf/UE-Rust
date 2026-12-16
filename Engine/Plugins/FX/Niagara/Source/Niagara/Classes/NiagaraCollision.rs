use std::sync::Arc;

/// Collision trace mode matching `ENiagaraCollisionMode`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCollisionMode {
    #[default]
    None = 0,
    SceneGeometry = 1,
    DepthBuffer = 2,
    DistanceField = 3,
}

/// Collision event record matching `FNiagaraCollisionEventPayload`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraCollisionEventPayload {
    pub collision_pos: [f32; 3],
    pub collision_normal: [f32; 3],
    pub collision_velocity: [f32; 3],
    pub particle_index: i32,
    pub physical_material_index: i32,
}

/// Queued CPU ray-trace request matching `FNiagaraCollisionTrace`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraCollisionTrace {
    pub hit_index: i32,
    pub start_pos: [f64; 3],
    pub end_pos: [f64; 3],
    pub channel: i32,
    pub b_trace_complex: bool,
    pub b_submitted: bool,
}

impl FNiagaraCollisionTrace {
    /// Construct a pending trace entry with no resolved hit yet.
    pub fn new(
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        channel: i32,
        b_trace_complex: bool,
    ) -> Self {
        Self {
            hit_index: -1,
            start_pos,
            end_pos,
            channel,
            b_trace_complex,
            b_submitted: false,
        }
    }
}

/// Blocking collision query result matching `FNiagaraDICollsionQueryResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraDICollsionQueryResult {
    pub collision_pos: [f64; 3],
    pub collision_normal: [f64; 3],
    pub collision_velocity: [f64; 3],
    pub physical_material_idx: i32,
    pub friction: f32,
    pub restitution: f32,
    pub is_inside_mesh: bool,
}

/// Collision world interface queried by synchronous and async CPU traces.
pub trait FCollisionWorldProvider: Send + Sync {
    /// Execute one line trace against world geometry and return the closest blocking hit.
    fn line_trace_single(
        &self,
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        trace_channel: i32,
        b_trace_complex: bool,
    ) -> Option<FNiagaraDICollsionQueryResult>;
}

/// Axis-aligned box collider with physical material parameters for deterministic CPU world traces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraCollisionBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub channel_mask: u32,
    pub friction: f32,
    pub restitution: f32,
    pub physical_material_idx: i32,
}

/// Analytic CPU collision scene implementing `FCollisionWorldProvider`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSceneCollisionWorld {
    pub boxes: Vec<FNiagaraCollisionBox>,
}

impl FNiagaraSceneCollisionWorld {
    /// Intersect segment `[start, end]` against a single box using slab clipping.
    fn intersect_box(
        start: [f64; 3],
        dir: [f64; 3],
        collider: &FNiagaraCollisionBox,
    ) -> Option<(f64, FNiagaraDICollsionQueryResult)> {
        let mut t_min = 0.0_f64;
        let mut t_max = 1.0_f64;
        let mut hit_normal = [0.0_f64; 3];
        let inside = (0..3)
            .all(|axis| start[axis] >= collider.min[axis] && start[axis] <= collider.max[axis]);
        for axis in 0..3 {
            if dir[axis].abs() <= 1.0e-12 {
                if start[axis] < collider.min[axis] || start[axis] > collider.max[axis] {
                    return None;
                }
                continue;
            }
            let inv_d = 1.0 / dir[axis];
            let mut t0 = (collider.min[axis] - start[axis]) * inv_d;
            let mut t1 = (collider.max[axis] - start[axis]) * inv_d;
            let mut sign = -1.0_f64;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
                sign = 1.0;
            }
            if t0 > t_min {
                t_min = t0;
                hit_normal = [0.0; 3];
                hit_normal[axis] = sign;
            }
            t_max = t_max.min(t1);
            if t_max < t_min {
                return None;
            }
        }
        let pos = std::array::from_fn(|i| start[i] + dir[i] * t_min);
        let normal = if inside && hit_normal == [0.0; 3] {
            let len = dir.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0e-12);
            dir.map(|v| -v / len)
        } else {
            hit_normal
        };
        Some((
            t_min,
            FNiagaraDICollsionQueryResult {
                collision_pos: pos,
                collision_normal: normal,
                collision_velocity: [0.0; 3],
                physical_material_idx: collider.physical_material_idx,
                friction: collider.friction,
                restitution: collider.restitution,
                is_inside_mesh: inside,
            },
        ))
    }
}

impl FCollisionWorldProvider for FNiagaraSceneCollisionWorld {
    fn line_trace_single(
        &self,
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        trace_channel: i32,
        _b_trace_complex: bool,
    ) -> Option<FNiagaraDICollsionQueryResult> {
        let dir = [
            end_pos[0] - start_pos[0],
            end_pos[1] - start_pos[1],
            end_pos[2] - start_pos[2],
        ];
        let channel_bit = 1_u32
            .checked_shl(trace_channel.max(0) as u32)
            .unwrap_or(u32::MAX);
        let mut best: Option<(f64, FNiagaraDICollsionQueryResult)> = None;
        for collider in &self.boxes {
            if collider.channel_mask != 0 && (collider.channel_mask & channel_bit) == 0 {
                continue;
            }
            if let Some((t, res)) = Self::intersect_box(start_pos, dir, collider)
                && best.is_none_or(|(best_t, _)| t < best_t)
            {
                best = Some((t, res));
            }
        }
        best.map(|(_, res)| res)
    }
}

/// Double-buffered synchronous and asynchronous CPU collision query batch.
#[derive(Clone, Default)]
pub struct FNiagaraDICollisionQueryBatch {
    pub batch_id: u64,
    pub b_cpu_collision_enabled: bool,
    collision_traces: [Vec<FNiagaraCollisionTrace>; 2],
    collision_results: Vec<FNiagaraDICollsionQueryResult>,
    collision_events: Vec<FNiagaraCollisionEventPayload>,
    curr_buffer: usize,
    collision_world: Option<Arc<dyn FCollisionWorldProvider>>,
}

impl FNiagaraDICollisionQueryBatch {
    /// Return the trace buffer index currently accepting asynchronous submissions.
    pub fn get_write_buffer_idx(&self) -> usize {
        self.curr_buffer
    }

    /// Return the trace buffer index currently holding previous-frame queries.
    pub fn get_read_buffer_idx(&self) -> usize {
        self.curr_buffer ^ 0x1
    }

    /// Swap active read and write trace buffers (`CurrBuffer ^ 1`).
    fn flip_buffers(&mut self) {
        self.curr_buffer ^= 0x1;
    }

    /// Reset batch state and attach a world query provider.
    pub fn init(&mut self, batch_id: u64, world: Option<Arc<dyn FCollisionWorldProvider>>) {
        self.batch_id = batch_id;
        self.b_cpu_collision_enabled = true;
        self.collision_world = world;
        self.collision_traces[0].clear();
        self.collision_traces[1].clear();
        self.collision_results.clear();
        self.collision_events.clear();
        self.curr_buffer = 0;
    }

    /// Replace the backing collision world provider without dropping queued traces.
    pub fn set_collision_world(&mut self, world: Option<Arc<dyn FCollisionWorldProvider>>) {
        self.collision_world = world;
    }

    /// Clear the active write buffer while preserving capacity for next frame.
    pub fn clear_write(&mut self) {
        self.collision_traces[self.curr_buffer].clear();
    }

    /// Flip buffers and dispatch queued traces onto the world provider.
    pub fn dispatch_queries(&mut self) {
        self.flip_buffers();
        let read_idx = self.get_read_buffer_idx();
        for trace in &mut self.collision_traces[read_idx] {
            trace.b_submitted = true;
            trace.hit_index = -1;
        }
    }

    /// Collect completed async trace results into `collision_results` and `collision_events`.
    pub fn collect_results(&mut self) {
        self.collision_results.clear();
        self.collision_events.clear();
        let Some(world) = self.collision_world.clone() else {
            return;
        };
        let read_idx = self.get_read_buffer_idx();
        let trace_count = self.collision_traces[read_idx].len();
        if trace_count == 0 {
            return;
        }
        for (trace_it, trace) in self.collision_traces[read_idx].iter_mut().enumerate() {
            if !trace.b_submitted {
                continue;
            }
            if let Some(hit) = world.line_trace_single(
                trace.start_pos,
                trace.end_pos,
                trace.channel,
                trace.b_trace_complex,
            ) {
                trace.hit_index = self.collision_results.len() as i32;
                self.collision_results.push(hit);
                self.collision_events.push(FNiagaraCollisionEventPayload {
                    collision_pos: hit.collision_pos.map(|v| v as f32),
                    collision_normal: hit.collision_normal.map(|v| v as f32),
                    collision_velocity: hit.collision_velocity.map(|v| v as f32),
                    particle_index: trace_it as i32,
                    physical_material_index: hit.physical_material_idx,
                });
            }
        }
    }

    /// Enqueue an async CPU trace if enabled and non-degenerate, returning its trace index or `-1`.
    pub fn submit_query(
        &mut self,
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        trace_channel: i32,
        b_trace_complex: bool,
    ) -> i32 {
        if !self.b_cpu_collision_enabled {
            return -1;
        }
        let dx = end_pos[0] - start_pos[0];
        let dy = end_pos[1] - start_pos[1];
        let dz = end_pos[2] - start_pos[2];
        if dx * dx + dy * dy + dz * dz <= 1.0e-8 {
            return -1;
        }
        let write_idx = self.get_write_buffer_idx();
        let index = self.collision_traces[write_idx].len() as i32;
        self.collision_traces[write_idx].push(FNiagaraCollisionTrace::new(
            start_pos,
            end_pos,
            trace_channel,
            b_trace_complex,
        ));
        index
    }

    /// Execute an immediate synchronous ray trace against the world provider.
    pub fn perform_query(
        &self,
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        trace_channel: i32,
        b_trace_complex: bool,
    ) -> Option<FNiagaraDICollsionQueryResult> {
        if !self.b_cpu_collision_enabled {
            return None;
        }
        let world = self.collision_world.as_ref()?;
        world.line_trace_single(start_pos, end_pos, trace_channel, b_trace_complex)
    }

    /// Look up the resolved hit for a previous-frame trace identifier.
    pub fn get_query_result(&self, trace_id: i32) -> Option<FNiagaraDICollsionQueryResult> {
        if trace_id < 0 {
            return None;
        }
        let read_idx = self.get_read_buffer_idx();
        let trace = self.collision_traces[read_idx].get(trace_id as usize)?;
        if trace.hit_index < 0 {
            return None;
        }
        self.collision_results
            .get(trace.hit_index as usize)
            .copied()
    }

    /// Return collision event payloads emitted by the last `collect_results` pass.
    pub fn get_collision_events(&self) -> &[FNiagaraCollisionEventPayload] {
        &self.collision_events
    }
}
