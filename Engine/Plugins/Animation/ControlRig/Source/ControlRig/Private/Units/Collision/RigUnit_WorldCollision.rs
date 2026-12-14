use super::{Arg, FControlRigExecuteContext, Memory, V};
use ue_core::transform::FVector;

pub trait IRigWorld {
    /// Sweep a sphere in world space and return the blocking contact and face normal.
    fn sphere_trace(
        &self,
        start: FVector,
        end: FVector,
        radius: f64,
        channel: &str,
    ) -> Result<Option<(FVector, FVector)>, String>;
}

impl FControlRigExecuteContext<'_> {
    /// Submit the rig-space trace in world coordinates and convert its impact back to the hierarchy.
    pub(super) fn sweep(&mut self, m: &mut Memory, args: &[Arg]) -> Result<(), String> {
        let &[start, end, channel, radius, hit, point, normal, _] = args else {
            return Err("Invalid sphere trace signature".into());
        };
        let a = self.component.position(m.get(start)?.vector()?);
        let b = self.component.position(m.get(end)?.vector()?);
        let radius = f64::from(m.get(radius)?.float()?);
        self.stats.traces += 1;
        let trace = self
            .world
            .sphere_trace(a, b, radius, m.get(channel)?.name()?)
            .map_err(|e| format!("Sweep: {e}"))?;
        let (location, direction) = if let Some((p, n)) = trace {
            self.stats.hits += 1;
            let scale = self.component.safe_scale_reciprocal();
            let v = self.component.rotation.inverse().rotate(n);
            (
                self.component.inverse_position(p),
                std::array::from_fn(|i| v[i] * scale[i]),
            )
        } else {
            ([0.; 3], [0., 0., 1.])
        };
        m.set(hit, V::Bool(trace.is_some()))
            .map_err(|e| format!("Trace flag: {e}"))?;
        m.set(point, V::coordinates(location))
            .map_err(|e| format!("Impact point: {e}"))?;
        m.set(normal, V::coordinates(direction))
            .map_err(|e| format!("Impact normal: {e}"))
    }
}
