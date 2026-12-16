use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};

/// Legacy scalar curve element matching UE 6 FRigCurve.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigCurve {
    pub name: String,
    pub index: i32,
    pub value: f32,
}

impl Default for FRigCurve {
    /// Construct a default zero-valued curve element.
    fn default() -> Self {
        Self {
            name: String::new(),
            index: -1,
            value: 0.0,
        }
    }
}

impl FRigCurve {
    /// Return this curve's element key.
    pub fn element_key(&self) -> FRigElementKey {
        FRigElementKey::new(self.name.clone(), ERigElementType::Curve)
    }
}

/// Legacy curve container matching UE 6 FRigCurveContainer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigCurveContainer {
    pub curves: Vec<FRigCurve>,
}

impl FRigCurveContainer {
    /// Append a named curve with initial `value` and return its index.
    pub fn add(&mut self, name: impl Into<String>, value: f32) -> usize {
        let idx = self.curves.len();
        self.curves.push(FRigCurve {
            name: name.into(),
            index: idx as i32,
            value,
        });
        idx
    }

    /// Look up a curve index by case-insensitive name.
    pub fn find_index(&self, name: &str) -> Option<usize> {
        self.curves
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
    }
}
