/// Single debug line primitive emitted by `UNiagaraDataInterfaceDebugDraw`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraDebugDrawLine {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub color: [f32; 4],
}

/// Per-instance debug draw command queue respecting a fixed maximum line budget.
#[derive(Clone, Debug)]
pub struct FNDIDebugDrawInstanceData {
    pub max_line_instances: usize,
    pub lines: Vec<FNiagaraDebugDrawLine>,
    pub dropped_lines: u64,
}

impl FNDIDebugDrawInstanceData {
    /// Allocate a debug draw buffer capped at `max_line_instances`.
    pub fn new(max_line_instances: usize) -> Self {
        Self {
            max_line_instances,
            lines: Vec::new(),
            dropped_lines: 0,
        }
    }

    /// Clear emitted lines at the start of a new frame.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.dropped_lines = 0;
    }

    /// Push one debug line if below `max_line_instances`, else increment `dropped_lines`.
    pub fn add_line(&mut self, start: [f32; 3], end: [f32; 3], color: [f32; 4]) -> bool {
        if self.lines.len() >= self.max_line_instances {
            self.dropped_lines += 1;
            return false;
        }
        self.lines.push(FNiagaraDebugDrawLine { start, end, color });
        true
    }

    /// Emit 12 edges of an axis-aligned box centered at `center` with `extents`.
    pub fn add_box(&mut self, center: [f32; 3], extents: [f32; 3], color: [f32; 4]) -> usize {
        let [cx, cy, cz] = center;
        let [ex, ey, ez] = extents;
        let corners = [
            [cx - ex, cy - ey, cz - ez],
            [cx + ex, cy - ey, cz - ez],
            [cx + ex, cy + ey, cz - ez],
            [cx - ex, cy + ey, cz - ez],
            [cx - ex, cy - ey, cz + ez],
            [cx + ex, cy - ey, cz + ez],
            [cx + ex, cy + ey, cz + ez],
            [cx - ex, cy + ey, cz + ez],
        ];
        let edges = [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        let mut emitted = 0usize;
        for (a, b) in edges {
            if self.add_line(corners[a], corners[b], color) {
                emitted += 1;
            }
        }
        emitted
    }

    /// Emit 3 orthogonal XYZ axis lines (red, green, blue) of `length` from `origin`.
    pub fn add_coordinate_system(&mut self, origin: [f32; 3], length: f32) -> usize {
        let mut emitted = 0usize;
        if self.add_line(
            origin,
            [origin[0] + length, origin[1], origin[2]],
            [1.0, 0.0, 0.0, 1.0],
        ) {
            emitted += 1;
        }
        if self.add_line(
            origin,
            [origin[0], origin[1] + length, origin[2]],
            [0.0, 1.0, 0.0, 1.0],
        ) {
            emitted += 1;
        }
        if self.add_line(
            origin,
            [origin[0], origin[1], origin[2] + length],
            [0.0, 0.0, 1.0, 1.0],
        ) {
            emitted += 1;
        }
        emitted
    }

    /// Emit a wireframe circle in the XY plane around `center` using `segments` edges.
    pub fn add_circle(
        &mut self,
        center: [f32; 3],
        radius: f32,
        segments: usize,
        color: [f32; 4],
    ) -> usize {
        let n = segments.max(3);
        let mut emitted = 0usize;
        for i in 0..n {
            let a0 = (i as f32 / n as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / n as f32) * std::f32::consts::TAU;
            let p0 = [
                center[0] + radius * a0.cos(),
                center[1] + radius * a0.sin(),
                center[2],
            ];
            let p1 = [
                center[0] + radius * a1.cos(),
                center[1] + radius * a1.sin(),
                center[2],
            ];
            if self.add_line(p0, p1, color) {
                emitted += 1;
            }
        }
        emitted
    }
}

/// Niagara Data Interface for emitting wireframe debug shapes (`UNiagaraDataInterfaceDebugDraw`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceDebugDraw {
    pub override_max_line_instances: u32,
}

impl Default for UNiagaraDataInterfaceDebugDraw {
    /// Construct a DebugDraw DI with UE 6 default line limit (`0` = default 2000 budget).
    fn default() -> Self {
        Self {
            override_max_line_instances: 0,
        }
    }
}

impl UNiagaraDataInterfaceDebugDraw {
    /// Return effective max line count (falling back to 2000 when override is 0).
    pub fn effective_max_lines(&self) -> usize {
        if self.override_max_line_instances == 0 {
            2000
        } else {
            self.override_max_line_instances as usize
        }
    }

    /// Allocate per-instance debug draw state.
    pub fn init_per_instance_data(&self) -> FNDIDebugDrawInstanceData {
        FNDIDebugDrawInstanceData::new(self.effective_max_lines())
    }

    /// Clear previous frame debug primitives on pre-simulate tick.
    pub fn per_instance_tick(&self, inst: &mut FNDIDebugDrawInstanceData) {
        inst.clear();
    }
}
