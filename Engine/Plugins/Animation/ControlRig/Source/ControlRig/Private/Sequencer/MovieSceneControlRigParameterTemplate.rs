use crate::movie_scene_control_rig_parameter_buffer::{
    FControlRigParameterTypedValue, FControlRigParameterValues,
};
use crate::movie_scene_control_rig_parameter_section::{
    FEnumParameterNameAndCurve, FIntegerParameterNameAndCurve, FSpaceControlNameAndChannel,
    UMovieSceneControlRigParameterSection,
};

/// Evaluated snapshot produced by FMovieSceneControlRigParameterTemplate.
#[derive(Debug, Default, Clone)]
pub struct FEvaluatedControlRigParameterSectionValues {
    pub parameters: FControlRigParameterValues,
}

/// Legacy MovieScene evaluation template for ControlRig parameter sections matching UE 6 FMovieSceneControlRigParameterTemplate.
#[derive(Debug, Default, Clone)]
pub struct FMovieSceneControlRigParameterTemplate {
    pub enums: Vec<FEnumParameterNameAndCurve>,
    pub integers: Vec<FIntegerParameterNameAndCurve>,
    pub spaces: Vec<FSpaceControlNameAndChannel>,
    pub scalar_names: Vec<String>,
}

impl FMovieSceneControlRigParameterTemplate {
    /// Build an evaluation template capturing curves from `section`.
    pub fn from_section(section: &UMovieSceneControlRigParameterSection) -> Self {
        Self {
            enums: section.enum_parameters.clone(),
            integers: section.integer_parameters.clone(),
            spaces: section.space_channels.clone(),
            scalar_names: section.scalar_parameters.keys().cloned().collect(),
        }
    }

    /// Evaluate enum, integer, space, and scalar curves from `section` at `frame`.
    pub fn evaluate_at_frame(
        &self,
        section: &UMovieSceneControlRigParameterSection,
        frame: i32,
    ) -> FEvaluatedControlRigParameterSectionValues {
        let mut out = FEvaluatedControlRigParameterSectionValues::default();
        for e in &self.enums {
            let val = e
                .keys
                .range(..=frame)
                .next_back()
                .map_or(e.default_value, |(_, &v)| v);
            out.parameters.set_value(
                e.parameter_name.clone(),
                FControlRigParameterTypedValue::Enum(val),
            );
        }
        for i in &self.integers {
            let val = i
                .keys
                .range(..=frame)
                .next_back()
                .map_or(i.default_value, |(_, &v)| v);
            out.parameters.set_value(
                i.parameter_name.clone(),
                FControlRigParameterTypedValue::Integer(val),
            );
        }
        for s in &self.spaces {
            if let Some(space_key) = s.space_curve.evaluate(frame) {
                out.parameters.set_value(
                    s.control_name.clone(),
                    FControlRigParameterTypedValue::Space(space_key),
                );
            }
        }
        for (name, curve) in &section.scalar_parameters {
            let val = curve.evaluate(frame);
            out.parameters
                .set_value(name.clone(), FControlRigParameterTypedValue::Scalar(val));
        }
        out
    }
}
