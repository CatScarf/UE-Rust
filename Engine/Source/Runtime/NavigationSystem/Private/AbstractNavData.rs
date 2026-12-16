use crate::navigation_data::ANavigationData;
use crate::navigation_path::{FNavPathPoint, FNavigationPath};
use ue_core::transform::FVector;

/// Trivial straight-line navigation data actor used when no navmesh is present matching UE 6 AAbstractNavData.
#[derive(Debug, Default, Clone)]
pub struct AAbstractNavData {
    pub base: ANavigationData,
}

impl AAbstractNavData {
    /// Produce a direct two-point path from `start` to `end` matching UE 6 AAbstractNavData::FindPathAbstract.
    pub fn find_path_abstract(&self, start: FVector, end: FVector) -> FNavigationPath {
        let mut path = FNavigationPath::default();
        path.path_points.push(FNavPathPoint::new(start));
        path.path_points.push(FNavPathPoint::new(end));
        path.mark_ready();
        path
    }
}
