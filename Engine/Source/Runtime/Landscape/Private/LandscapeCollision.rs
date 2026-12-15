use super::{ALandscapeProxy, FLandscapeComponentDataInterface, ULandscapeComponent};
use ue_core::transform::FTransform;

impl FLandscapeComponentDataInterface<'_> {
    /// Interpolate the collision triangle on the same diagonal used by the surface mesh.
    pub fn height_at(&self, point: [f64; 2]) -> Option<f64> {
        if !point.iter().all(|v| v.is_finite()) {
            return None;
        }
        let [x, y] = point.map(|v| v.clamp(0., self.quads as f64));
        let [i, j] = [x, y].map(|v| (v as usize).min(self.quads - 1));
        let [u, v] = [x - i as f64, y - j as f64];
        let h00 = f64::from(self.vertex(i, j)?.height);
        let h11 = f64::from(self.vertex(i + 1, j + 1)?.height);
        let edge = if u < v {
            self.vertex(i, j + 1)
        } else {
            self.vertex(i + 1, j)
        }?;
        Some(h00 * (1. - u.max(v)) + h11 * u.min(v) + f64::from(edge.height) * (u - v).abs())
    }
}

impl ALandscapeProxy {
    /// Convert global section coordinates to the local grid of a streaming proxy.
    pub fn component_base(&self, component: &ULandscapeComponent) -> Result<[i32; 2], String> {
        let mut result = [0; 2];
        for (axis, out) in result.iter_mut().enumerate() {
            *out = component.section[axis]
                .checked_sub(self.section_base[axis])
                .ok_or("Landscape section overflow")?;
        }
        Ok(result)
    }

    /// Locate a tile in signed landscape coordinates and transform its sampled elevation to world space.
    pub fn height_at_location(
        &self,
        actor: FTransform,
        location: [f64; 3],
    ) -> Result<Option<f64>, String> {
        if actor.scale.contains(&0.) || !location.iter().all(|v| v.is_finite()) {
            return Err("Invalid height query transform or position".into());
        }
        let Some(first) = self.components.first() else {
            return Ok(None);
        };
        let span = (first.subsection * first.count) as f64;
        let [x, y, _] = actor.inverse_position(location);
        let key = std::array::from_fn(|i| {
            (([x, y][i] + f64::from(self.section_base[i])) / span).floor() as i32
        });
        let Some(index) = self.grid.get(&key) else {
            return Ok(None);
        };
        let tile = &self.components[*index];
        let [bx, by] = self
            .component_base(tile)
            .map_err(|e| format!("Component offset: {e}"))?;
        let data = self.data(tile).map_err(|e| format!("Height field: {e}"))?;
        let height = data
            .height_at([x - f64::from(bx), y - f64::from(by)])
            .ok_or("Invalid height field coordinates")?;
        Ok(Some(actor.position([x, y, height])[2]))
    }
}
