use super::archive::{FActorDescArchive, Guid};
use std::array;
use ue_core::{
    archive::FArchive,
    base64::FBase64,
    transform::{FQuat, FTransform, FVector},
};

#[derive(Debug)]
pub struct FWorldPartitionRelativeBounds {
    pub center: FVector,
    pub rotation: FQuat,
    pub extents: FVector,
}

impl FWorldPartitionRelativeBounds {
    /// Read the oriented box and retain only bounds marked valid by the producer.
    fn read(ar: &mut FArchive<'_>) -> Result<Option<Self>, String> {
        let center = ar
            .doubles()
            .map_err(|e| format!("Bounds center failed: {e}"))?;
        let rotation = ar
            .doubles()
            .map_err(|e| format!("Bounds orientation failed: {e}"))?;
        let extents = ar
            .doubles()
            .map_err(|e| format!("Bounds extents failed: {e}"))?;
        if !ar
            .boolean()
            .map_err(|e| format!("Bounds validity failed: {e}"))?
        {
            return Ok(None);
        }
        if (rotation.iter().map(|x| x * x).sum::<f64>() - 1.).abs() > 0.001 {
            return Err("Invalid bounds rotation".into());
        }
        Ok(Some(Self {
            center,
            rotation: FQuat(rotation),
            extents,
        }))
    }

    /// Project the transformed box axes onto the three world axes.
    pub fn world_box(&self, t: FTransform) -> (FVector, FVector) {
        let rotation = t.rotation.compose(self.rotation);
        let mut half = [0.; 3];
        for axis in 0..3 {
            let mut point = [0.; 3];
            point[axis] = self.extents[axis] * t.scale[axis];
            let delta = rotation.rotate(point);
            half = array::from_fn(|i| half[i] + delta[i].abs());
        }
        (t.position(self.center), half.map(|v| 2. * v))
    }
}

#[derive(Debug)]
pub struct FWorldPartitionActorDesc {
    pub guid: Guid,
    pub class: String,
    pub label: String,
    pub relative: FTransform,
    pub runtime: Option<FWorldPartitionRelativeBounds>,
    pub editor: Option<FWorldPartitionRelativeBounds>,
    pub parent: Guid,
    pub folder: Guid,
    pub absolute: [bool; 3],
}

impl FWorldPartitionActorDesc {
    /// Deserialize the spatial part of a World Partition actor metadata tag.
    pub fn decode(text: &str, object: &str) -> Result<Self, String> {
        let bytes =
            FBase64::decode(text).map_err(|e| format!("Actor metadata encoding failed: {e}"))?;
        let mut ar = FArchive::new(&bytes);
        let version = FActorDescArchive::versions(&mut ar)
            .map_err(|e| format!("Actor versions failed: {e}"))?;
        if ar
            .boolean()
            .map_err(|e| format!("Default actor flag failed: {e}"))?
        {
            return Err("Expected an actor instance descriptor".into());
        }
        let mut class = String::new();
        for kind in ["base", "native"] {
            ar.string()
                .map_err(|e| format!("{kind} class package failed: {e}"))?;
            class = ar
                .string()
                .map_err(|e| format!("{kind} class name failed: {e}"))?;
        }
        let guid = ar.guid().map_err(|e| format!("Actor ID failed: {e}"))?;
        let relative =
            FTransform::read(&mut ar).map_err(|e| format!("Actor transform failed: {e}"))?;
        let runtime = FWorldPartitionRelativeBounds::read(&mut ar)
            .map_err(|e| format!("Runtime bounds failed: {e}"))?;
        let editor = FWorldPartitionRelativeBounds::read(&mut ar)
            .map_err(|e| format!("Editor bounds failed: {e}"))?;
        let label = FActorDescArchive::label(&mut ar)
            .map_err(|e| format!("Failed to resolve label: {e}"))?
            .filter(|s| s != "None" && !s.is_empty())
            .unwrap_or_else(|| object.to_string());
        let (parent, absolute) = FActorDescArchive::parent(&mut ar, version)
            .map_err(|e| format!("Attachment failed: {e}"))?;
        let folder = ar.guid().map_err(|e| format!("Actor folder failed: {e}"))?;
        Ok(Self {
            guid,
            class,
            label,
            relative,
            runtime,
            editor,
            parent,
            absolute,
            folder,
        })
    }
}
