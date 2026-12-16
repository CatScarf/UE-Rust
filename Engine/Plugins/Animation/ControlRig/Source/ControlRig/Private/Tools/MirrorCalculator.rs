use rig_vm::rig_vm_math_library::ERigVMAxis;
use std::collections::{BTreeMap, BTreeSet};

/// Spatial item submitted to the mirror calculator matching UE 6 UE::AIE::FMirrorItem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMirrorItem {
    pub id: u64,
    pub location: [f64; 3],
}

impl FMirrorItem {
    /// Create a mirror item with an identifier and world/rig location.
    pub const fn new(id: u64, location: [f64; 3]) -> Self {
        Self { id, location }
    }
}

/// Symmetric pairing results produced by FMirrorCalculator matching UE 6 FMirrorItemResults.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMirrorItemResults {
    pub mirrored_items: BTreeMap<usize, usize>,
    pub exactly_on_axis: BTreeSet<usize>,
    pub not_on_axis: BTreeSet<usize>,
}

/// Plane-symmetry item matcher matching UE 6 UE::AIE::FMirrorCalculator.
#[derive(Debug, Default, Clone, Copy)]
pub struct FMirrorCalculator;

impl FMirrorCalculator {
    /// Return true when `item_less` and `item_greater` are symmetric across `axis_location`.
    fn is_mirror(
        item_less: &FMirrorItem,
        item_greater: &FMirrorItem,
        axis_location: f64,
        tolerance: f64,
        mirror_index: usize,
        other_index: [usize; 2],
    ) -> bool {
        let d_less = axis_location - item_less.location[mirror_index];
        let d_greater = item_greater.location[mirror_index] - axis_location;
        (d_less - d_greater).abs() <= tolerance
            && (item_less.location[other_index[0]] - item_greater.location[other_index[0]]).abs()
                <= tolerance
            && (item_less.location[other_index[1]] - item_greater.location[other_index[1]]).abs()
                <= tolerance
    }

    /// Partition items into symmetric pairs, on-axis items, and unmatched items.
    pub fn find_mirrored_items(
        &self,
        items: &[FMirrorItem],
        mirror_axis: ERigVMAxis,
        axis_location: f64,
        tolerance: f64,
    ) -> FMirrorItemResults {
        let (mirror_index, other_index) = match mirror_axis {
            ERigVMAxis::Y => (1, [0, 2]),
            ERigVMAxis::Z => (2, [0, 1]),
            _ => (0, [1, 2]),
        };

        let mut results = FMirrorItemResults::default();
        let mut items_less = Vec::new();
        let mut items_more = Vec::new();

        for (index, item) in items.iter().enumerate() {
            let delta = item.location[mirror_index] - axis_location;
            if delta.abs() <= tolerance {
                results.exactly_on_axis.insert(index);
            } else if item.location[mirror_index] < axis_location {
                items_less.push(index);
            } else {
                items_more.push(index);
            }
        }

        for less_index in items_less {
            let less_item = &items[less_index];
            let matched = items_more.iter().position(|&more_index| {
                Self::is_mirror(
                    less_item,
                    &items[more_index],
                    axis_location,
                    tolerance,
                    mirror_index,
                    other_index,
                )
            });
            if let Some(pos) = matched {
                let more_index = items_more.remove(pos);
                results.mirrored_items.insert(less_index, more_index);
                results.mirrored_items.insert(more_index, less_index);
            } else {
                results.not_on_axis.insert(less_index);
            }
        }

        for more_index in items_more {
            results.not_on_axis.insert(more_index);
        }

        results
    }
}
