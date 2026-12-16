use crate::{archive::FArchive, box_sphere_bounds::FBoxSphereBounds};

impl FBoxSphereBounds {
    /// Decode the origin, extent and radius of a native bounds property.
    pub fn from_property(data: &[u8]) -> Result<Self, String> {
        let [x, y, z, dx, dy, dz, sphere_radius] =
            Self::read_components(data).map_err(|e| format!("Read box and sphere: {e}"))?;
        Self {
            origin: [x, y, z],
            box_extent: [dx, dy, dz],
            sphere_radius,
        }
        .validated()
        .map_err(|e| format!("Check serialized bounds: {e}"))
    }

    /// Read a tagged sphere radius at its original precision.
    pub fn read_radius(data: &[u8]) -> Result<f64, String> {
        Self::read_components(data)
            .map(|[radius]| radius)
            .map_err(|e| format!("Read radius: {e}"))
    }

    /// Validate both tagged and binary representations before deriving a render box.
    pub fn validated(self) -> Result<Self, String> {
        if self.origin.into_iter().any(|x| !x.is_finite())
            || self
                .box_extent
                .into_iter()
                .chain([self.sphere_radius])
                .any(|x| x < 0. || !x.is_finite())
        {
            return Err(format!("Invalid static mesh bounds {self:?}"));
        }
        Ok(self)
    }

    /// Decode a component expansion vector in its serialized coordinate precision.
    pub fn read_extension(data: &[u8]) -> Result<[f64; 3], String> {
        Self::read_components(data).map_err(|e| format!("Read bounds extension: {e}"))
    }

    /// Promote legacy coordinates without narrowing large-world positions.
    fn read_components<const N: usize>(data: &[u8]) -> Result<[f64; N], String> {
        let mut ar = FArchive::new(data);
        if data.len() == N * 8 {
            return ar
                .doubles()
                .map_err(|e| format!("Read {N} large-world values: {e}"));
        }
        if data.len() != N * 4 {
            return Err(format!("Invalid length {} for {N} coordinates", data.len()));
        }
        let mut result = [0.; N];
        for (index, value) in result.iter_mut().enumerate() {
            let bits = ar
                .i32("Bounds")
                .map_err(|e| format!("Coordinate {index}: {e}"))?;
            let component = f32::from_bits(bits as u32);
            if !component.is_finite() {
                return Err(format!("Non-finite legacy bound at {index}"));
            }
            *value = f64::from(component);
        }
        Ok(result)
    }
}
