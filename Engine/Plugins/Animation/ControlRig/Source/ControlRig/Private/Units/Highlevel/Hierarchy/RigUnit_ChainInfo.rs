use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Queries interpolated transform, tangent, and arc length along an item chain matching UE 6 FRigUnit_ChainInfo_Segment.
#[derive(Debug, Clone)]
pub struct FRigUnitChainInfoSegment {
    pub items: Vec<FRigElementKey>,
    pub param: f32,
    pub initial: bool,
    pub interpolated_transform: FTransform,
    pub segment_index: i32,
    pub segment_param: f32,
    pub chain_length: f32,
    pub segment_length: f32,
    pub tangent: [f64; 3],
}

impl Default for FRigUnitChainInfoSegment {
    /// Initialize with identity transform and `+X` default tangent.
    fn default() -> Self {
        Self {
            items: Vec::new(),
            param: 0.0,
            initial: false,
            interpolated_transform: FTransform::identity(),
            segment_index: 0,
            segment_param: 0.0,
            chain_length: 0.0,
            segment_length: 0.0,
            tangent: [1.0, 0.0, 0.0],
        }
    }
}

impl FRigUnit for FRigUnitChainInfoSegment {
    /// Compute cumulative segment lengths and sample the chain at normalized `param`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.chain_length = 0.0;
        self.segment_index = 0;
        self.segment_param = 0.0;
        let xf_type = if self.initial {
            ERigTransformType::InitialGlobal
        } else {
            ERigTransformType::CurrentGlobal
        };
        let mut pts: Vec<FTransform> = Vec::with_capacity(self.items.len());
        for key in &self.items {
            if let Some(idx) = context.hierarchy.index_of(key) {
                pts.push(context.hierarchy.get_transform(idx, xf_type));
            }
        }
        if pts.len() < 2 {
            if let Some(&first) = pts.first() {
                self.interpolated_transform = first;
            }
            return;
        }
        let mut seg_lens = Vec::with_capacity(pts.len() - 1);
        for w in pts.windows(2) {
            let d =
                math_lib::vec3_len(math_lib::vec3_sub(w[1].translation, w[0].translation)) as f32;
            seg_lens.push(d);
            self.chain_length += d;
        }
        let target_dist = self.param.clamp(0.0, 1.0) * self.chain_length;
        let mut accum = 0.0f32;
        for (i, &len) in seg_lens.iter().enumerate() {
            if accum + len >= target_dist || i + 1 == seg_lens.len() {
                self.segment_index = i as i32;
                self.segment_length = len;
                self.segment_param = if len > 1.0e-6 {
                    ((target_dist - accum) / len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let p0 = pts[i].translation;
                let p1 = pts[i + 1].translation;
                let mut xf = pts[i];
                xf.translation = math_lib::vec3_lerp(p0, p1, f64::from(self.segment_param));
                self.interpolated_transform = xf;
                self.tangent = math_lib::vec3_safe_normal(math_lib::vec3_sub(p1, p0));
                break;
            }
            accum += len;
        }
    }
}
