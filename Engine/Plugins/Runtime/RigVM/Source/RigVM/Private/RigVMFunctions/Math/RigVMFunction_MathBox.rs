use crate::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Axis-aligned 3D bounding box matching UE 6 FBox.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub is_valid: bool,
}

impl FRigVMBox {
    /// Create an invalid empty box matching FBox(EForceInit::ForceInit).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Expand this box to enclose Point matching FBox::operator+=.
    pub fn include_point(&mut self, p: [f64; 3]) {
        if self.is_valid {
            for i in 0..3 {
                self.min[i] = self.min[i].min(p[i]);
                self.max[i] = self.max[i].max(p[i]);
            }
        } else {
            self.min = p;
            self.max = p;
            self.is_valid = true;
        }
    }

    /// Return the geometric center of the box.
    pub fn center(&self) -> [f64; 3] {
        math_lib::vec3_scale(math_lib::vec3_add(self.min, self.max), 0.5)
    }

    /// Return the full dimensions (Max - Min).
    pub fn size(&self) -> [f64; 3] {
        math_lib::vec3_sub(self.max, self.min)
    }

    /// Return the half-extents (0.5 * (Max - Min)).
    pub fn extent(&self) -> [f64; 3] {
        math_lib::vec3_scale(self.size(), 0.5)
    }

    /// Shift the box by Offset.
    pub fn shift_by(&self, offset: [f64; 3]) -> Self {
        Self {
            min: math_lib::vec3_add(self.min, offset),
            max: math_lib::vec3_add(self.max, offset),
            is_valid: self.is_valid,
        }
    }

    /// Move the box center to Destination while preserving its extents.
    pub fn move_to(&self, destination: [f64; 3]) -> Self {
        let offset = math_lib::vec3_sub(destination, self.center());
        self.shift_by(offset)
    }

    /// Expand the box symmetrically by Amount on all sides.
    pub fn expand_by(&self, amount: f64) -> Self {
        Self {
            min: [
                self.min[0] - amount,
                self.min[1] - amount,
                self.min[2] - amount,
            ],
            max: [
                self.max[0] + amount,
                self.max[1] + amount,
                self.max[2] + amount,
            ],
            is_valid: self.is_valid,
        }
    }

    /// Transform all 8 corners of the box by Transform and enclose the transformed AABB.
    pub fn transform_by(&self, xform: &FTransform) -> Self {
        if !self.is_valid {
            return Self::empty();
        }
        let mut out = Self::empty();
        for ix in 0..2 {
            for iy in 0..2 {
                for iz in 0..2 {
                    let corner = [
                        if ix == 0 { self.min[0] } else { self.max[0] },
                        if iy == 0 { self.min[1] } else { self.max[1] },
                        if iz == 0 { self.min[2] } else { self.max[2] },
                    ];
                    out.include_point(math_lib::transform_position(xform, corner));
                }
            }
        }
        out
    }

    /// Compute squared Euclidean distance from Point to the box surface (0 when inside).
    pub fn compute_squared_distance_to_point(&self, p: [f64; 3]) -> f64 {
        let mut dist_sq = 0.0;
        for i in 0..3 {
            if p[i] < self.min[i] {
                let d = p[i] - self.min[i];
                dist_sq += d * d;
            } else if p[i] > self.max[i] {
                let d = p[i] - self.max[i];
                dist_sq += d * d;
            }
        }
        dist_sq
    }

    /// Return true if Point lies inside or on the boundary of the box.
    pub fn is_inside_or_on(&self, p: [f64; 3]) -> bool {
        p[0] >= self.min[0]
            && p[0] <= self.max[0]
            && p[1] >= self.min[1]
            && p[1] <= self.max[1]
            && p[2] >= self.min[2]
            && p[2] <= self.max[2]
    }

    /// Compute box volume (dx * dy * dz).
    pub fn volume(&self) -> f64 {
        let s = self.size();
        s[0] * s[1] * s[2]
    }
}

/// Box math node suite matching UE 6 RigVMFunction_MathBox.
pub struct FRigVMFunctionMathBoxOps;

impl FRigVMFunctionMathBoxOps {
    /// Build a bounding box from an array of positions (defaulting to origin when empty).
    pub fn from_array(array: &[[f64; 3]]) -> (FRigVMBox, [f64; 3], [f64; 3], [f64; 3], [f64; 3]) {
        let mut b = FRigVMBox::empty();
        for &p in array {
            b.include_point(p);
        }
        if array.is_empty() {
            b.include_point([0.0; 3]);
        }
        (b, b.min, b.max, b.center(), b.size())
    }

    /// Return whether the box is valid.
    pub fn is_valid(b: &FRigVMBox) -> bool {
        b.is_valid
    }

    /// Return center if valid, else zero vector.
    pub fn get_center(b: &FRigVMBox) -> [f64; 3] {
        if b.is_valid { b.center() } else { [0.0; 3] }
    }

    /// Return (size, extent) if valid, else zeros.
    pub fn get_size(b: &FRigVMBox) -> ([f64; 3], [f64; 3]) {
        if b.is_valid {
            (b.size(), b.extent())
        } else {
            ([0.0; 3], [0.0; 3])
        }
    }

    /// Shift box by Amount if valid, else return an invalid empty box.
    pub fn shift(b: &FRigVMBox, amount: [f64; 3]) -> FRigVMBox {
        if b.is_valid {
            b.shift_by(amount)
        } else {
            FRigVMBox::empty()
        }
    }

    /// Move box center to Center if valid, else return an invalid empty box.
    pub fn move_to(b: &FRigVMBox, center: [f64; 3]) -> FRigVMBox {
        if b.is_valid {
            b.move_to(center)
        } else {
            FRigVMBox::empty()
        }
    }

    /// Expand box by Amount if valid, else return an invalid empty box.
    pub fn expand(b: &FRigVMBox, amount: f64) -> FRigVMBox {
        if b.is_valid {
            b.expand_by(amount)
        } else {
            FRigVMBox::empty()
        }
    }

    /// Transform box by Transform if valid, else return an invalid empty box.
    pub fn transform(b: &FRigVMBox, xform: &FTransform) -> FRigVMBox {
        if b.is_valid {
            b.transform_by(xform)
        } else {
            FRigVMBox::empty()
        }
    }

    /// Compute distance (or squared distance) from Position to Box, returning (valid, distance).
    pub fn get_distance(b: &FRigVMBox, position: [f64; 3], square: bool) -> (bool, f32) {
        if !b.is_valid {
            return (false, 0.0);
        }
        let mut d = b.compute_squared_distance_to_point(position) as f32;
        if !square && d >= 0.0 {
            d = d.sqrt();
        }
        (true, d)
    }

    /// Return true when Box is valid and contains Position.
    pub fn is_inside(b: &FRigVMBox, position: [f64; 3]) -> bool {
        b.is_valid && b.is_inside_or_on(position)
    }

    /// Return Box volume or 0 when invalid.
    pub fn get_volume(b: &FRigVMBox) -> f32 {
        if b.is_valid { b.volume() as f32 } else { 0.0 }
    }
}
