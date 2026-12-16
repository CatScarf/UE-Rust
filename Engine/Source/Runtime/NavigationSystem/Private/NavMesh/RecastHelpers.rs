use crate::navigation_system_types::FNavBox;
use ue_core::transform::FVector;

/// Convert a UE Z-up coordinate `(x, y, z)` to Recast Y-up coordinate `(-x, z, -y)` matching UE 6 Unreal2RecastPoint.
pub fn unreal_to_recast_point(unreal: FVector) -> FVector {
    [-unreal[0], unreal[2], -unreal[1]]
}

/// Convert a Recast Y-up coordinate `(rx, ry, rz)` back to UE Z-up `(-rx, -rz, ry)` matching UE 6 Recast2UnrealPoint.
pub fn recast_to_unreal_point(recast: FVector) -> FVector {
    [-recast[0], -recast[2], recast[1]]
}

/// Convert a UE bounding box to a Recast bounding box matching UE 6 Unreal2RecastBox.
pub fn unreal_to_recast_box(unreal_box: &FNavBox) -> FNavBox {
    let mut out = FNavBox::default();
    if unreal_box.is_valid {
        out.contain_point(unreal_to_recast_point(unreal_box.min));
        out.contain_point(unreal_to_recast_point(unreal_box.max));
    }
    out
}

/// Convert a Recast bounding box back to a UE bounding box matching UE 6 Recast2UnrealBox.
pub fn recast_to_unreal_box(recast_box: &FNavBox) -> FNavBox {
    let mut out = FNavBox::default();
    if recast_box.is_valid {
        out.contain_point(recast_to_unreal_point(recast_box.min));
        out.contain_point(recast_to_unreal_point(recast_box.max));
    }
    out
}

/// Unpack a Recast RGBA `u32` debug color into `[r, g, b, a]` matching UE 6 Recast2UnrealColor.
pub fn recast_to_unreal_color(recast_color: u32) -> [u8; 4] {
    [
        (recast_color & 0xFF) as u8,
        ((recast_color >> 8) & 0xFF) as u8,
        ((recast_color >> 16) & 0xFF) as u8,
        ((recast_color >> 24) & 0xFF) as u8,
    ]
}
