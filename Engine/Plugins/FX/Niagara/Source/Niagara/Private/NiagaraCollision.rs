/// Owner tag attached to Niagara collision queries (`FNiagaraDICollisionQueryBatch::CollisionTagName`).
pub const NIAGARA_COLLISION_TAG_NAME: &str = "Niagara";

/// Trace tag attached to Niagara collision queries (`FNiagaraDICollisionQueryBatch::TraceTagName`).
pub const NIAGARA_TRACE_TAG_NAME: &str = "NiagaraCollision";

/// Minimum squared trace distance matching UE `SMALL_NUMBER`.
pub const NIAGARA_COLLISION_SMALL_NUMBER: f64 = 1.0e-8;

/// Collision channel index mirroring UE `ECollisionChannel`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCollisionChannel {
    #[default]
    WorldStatic = 0,
    WorldDynamic = 1,
    Pawn = 2,
    Visibility = 3,
    Camera = 4,
    PhysicsBody = 5,
}

/// Physical material surface properties copied from a blocking hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraPhysMaterialSample {
    pub surface_type: u32,
    pub friction: f32,
    pub restitution: f32,
}

/// Single line-trace hit returned by a world collision backend.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraLineTraceHit {
    pub blocking_hit: bool,
    pub start_penetrating: bool,
    pub impact_point: [f64; 3],
    pub impact_normal: [f64; 3],
    pub phys_material: Option<FNiagaraPhysMaterialSample>,
}

/// Collision query result matching UE `FNiagaraDICollsionQueryResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraDiCollisionQueryResult {
    pub is_inside_mesh: bool,
    pub collision_pos: [f64; 3],
    pub collision_normal: [f64; 3],
    pub physical_material_idx: u32,
    pub friction: f32,
    pub restitution: f32,
}

impl FNiagaraDiCollisionQueryResult {
    /// Populate a collision result from a blocking line-trace hit matching UE `CollectResults`.
    pub fn from_hit(hit: &FNiagaraLineTraceHit) -> Self {
        let (mat_idx, friction, restitution) = match hit.phys_material {
            Some(m) => (m.surface_type, m.friction, m.restitution),
            None => (0, 0.0, 0.0),
        };
        Self {
            is_inside_mesh: hit.start_penetrating,
            collision_pos: hit.impact_point,
            collision_normal: hit.impact_normal,
            physical_material_idx: mat_idx,
            friction,
            restitution,
        }
    }
}

/// Queued trace record stored in one of the double-buffered trace arrays.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraCollisionTrace {
    pub start_pos: [f64; 3],
    pub end_pos: [f64; 3],
    pub channel: ENiagaraCollisionChannel,
    pub trace_complex: bool,
    pub trace_handle: Option<u64>,
    pub hit_index: Option<usize>,
}

/// Double-buffered async and sync collision query batch matching `FNiagaraDICollisionQueryBatch`.
#[derive(Clone, Debug)]
pub struct FNiagaraDiCollisionQueryBatch {
    pub cpu_collision_enabled: bool,
    pub read_buffer_idx: usize,
    pub collision_traces: [Vec<FNiagaraCollisionTrace>; 2],
    pub collision_results: Vec<FNiagaraDiCollisionQueryResult>,
    pub next_trace_handle: u64,
}

impl Default for FNiagaraDiCollisionQueryBatch {
    /// Construct an enabled double-buffered collision query batch.
    fn default() -> Self {
        Self {
            cpu_collision_enabled: true,
            read_buffer_idx: 0,
            collision_traces: [Vec::new(), Vec::new()],
            collision_results: Vec::new(),
            next_trace_handle: 1,
        }
    }
}

impl FNiagaraDiCollisionQueryBatch {
    /// Return the current read buffer index.
    pub fn get_read_buffer_idx(&self) -> usize {
        self.read_buffer_idx
    }

    /// Return the current write buffer index (opposite of read buffer).
    pub fn get_write_buffer_idx(&self) -> usize {
        1 - self.read_buffer_idx
    }

    /// Swap read and write trace buffers and clear the new write buffer (`FlipBuffers`).
    pub fn flip_buffers(&mut self) {
        self.read_buffer_idx = 1 - self.read_buffer_idx;
        let write_idx = self.get_write_buffer_idx();
        self.collision_traces[write_idx].clear();
    }

    /// Queue an asynchronous line-trace query if length squared exceeds `SMALL_NUMBER` (`SubmitQuery`).
    pub fn submit_query(
        &mut self,
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        channel: ENiagaraCollisionChannel,
        trace_complex: bool,
    ) -> Option<usize> {
        if !self.cpu_collision_enabled {
            return None;
        }
        let dx = end_pos[0] - start_pos[0];
        let dy = end_pos[1] - start_pos[1];
        let dz = end_pos[2] - start_pos[2];
        if dx * dx + dy * dy + dz * dz <= NIAGARA_COLLISION_SMALL_NUMBER {
            return None;
        }
        let write_idx = self.get_write_buffer_idx();
        let trace_idx = self.collision_traces[write_idx].len();
        self.collision_traces[write_idx].push(FNiagaraCollisionTrace {
            start_pos,
            end_pos,
            channel,
            trace_complex,
            trace_handle: None,
            hit_index: None,
        });
        Some(trace_idx)
    }

    /// Flip buffers and dispatch queued traces through an async trace callback (`DispatchQueries`).
    pub fn dispatch_queries<F>(&mut self, mut issue_async_trace: F) -> usize
    where
        F: FnMut(&FNiagaraCollisionTrace, usize) -> u64,
    {
        self.flip_buffers();
        let read_idx = self.read_buffer_idx;
        let count = self.collision_traces[read_idx].len();
        for (i, trace) in self.collision_traces[read_idx].iter_mut().enumerate() {
            let handle = issue_async_trace(trace, i);
            trace.trace_handle = Some(handle);
        }
        count
    }

    /// Collect completed async trace hits into `collision_results` (`CollectResults`).
    pub fn collect_results<F>(&mut self, mut query_trace_data: F) -> usize
    where
        F: FnMut(u64) -> Option<Vec<FNiagaraLineTraceHit>>,
    {
        let read_idx = self.read_buffer_idx;
        if self.collision_traces[read_idx].is_empty() {
            return 0;
        }
        self.collision_results.clear();
        for trace in &mut self.collision_traces[read_idx] {
            trace.hit_index = None;
            let Some(handle) = trace.trace_handle else {
                continue;
            };
            if let Some(hits) = query_trace_data(handle)
                && let Some(first_blocking) = hits.iter().find(|h| h.blocking_hit)
            {
                let res_idx = self.collision_results.len();
                self.collision_results
                    .push(FNiagaraDiCollisionQueryResult::from_hit(first_blocking));
                trace.hit_index = Some(res_idx);
            }
        }
        self.collision_results.len()
    }

    /// Execute a synchronous single-line collision query (`PerformQuery`).
    pub fn perform_query<F>(
        &self,
        start_pos: [f64; 3],
        end_pos: [f64; 3],
        channel: ENiagaraCollisionChannel,
        trace_complex: bool,
        mut sync_line_trace: F,
    ) -> Option<FNiagaraDiCollisionQueryResult>
    where
        F: FnMut(
            [f64; 3],
            [f64; 3],
            ENiagaraCollisionChannel,
            bool,
        ) -> Option<FNiagaraLineTraceHit>,
    {
        if !self.cpu_collision_enabled {
            return None;
        }
        let hit = sync_line_trace(start_pos, end_pos, channel, trace_complex)?;
        if !hit.blocking_hit {
            return None;
        }
        Some(FNiagaraDiCollisionQueryResult::from_hit(&hit))
    }

    /// Retrieve collected collision result for `trace_id` (`GetQueryResult`).
    pub fn get_query_result(&self, trace_id: usize) -> Option<FNiagaraDiCollisionQueryResult> {
        let trace = self.collision_traces[self.read_buffer_idx].get(trace_id)?;
        let res_idx = trace.hit_index?;
        self.collision_results.get(res_idx).copied()
    }
}
