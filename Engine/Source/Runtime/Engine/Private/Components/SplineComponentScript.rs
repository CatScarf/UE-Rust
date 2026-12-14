use crate::{spline_component::USplineComponent, spline_mesh_component::USplineMeshComponent};
use core_uobject::frame::Value;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default, Clone)]
pub(super) struct FSplineBindings {
    runtime: BTreeMap<i32, USplineComponent>,
    curves: BTreeMap<i32, Arc<USplineComponent>>,
    meshes: BTreeMap<i32, USplineMeshComponent>,
    pending: BTreeMap<i32, USplineMeshComponent>,
    pub published: BTreeMap<i32, USplineMeshComponent>,
}

impl FSplineBindings {
    /// Bind a placed curve without copying its sample tables into each script instance.
    pub fn bind(&mut self, id: i32, component: Arc<USplineComponent>) {
        self.curves.insert(id, component);
    }

    /// Register a default spline independently of the map's serialized export indices.
    pub fn create(&mut self, id: i32, pose: ue_core::transform::FTransform) -> Result<(), String> {
        let curve = USplineComponent::from_points(pose, &[[0.; 3], [100., 0., 0.]])
            .map_err(|e| format!("Default spline: {e}"))?;
        self.runtime.insert(id, curve);
        Ok(())
    }

    /// Convert script positions to local knots before replacing or mutating the curve.
    fn runtime_call(
        component: &mut USplineComponent,
        name: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let local = |v: [f64; 3], space: i32| match space {
            0 => Ok(v),
            1 => Ok(component.transform.inverse_position(v)),
            _ => Err(format!("Invalid spline space {space}")),
        };
        match (name, args) {
            ("SetSplinePoints", [Value::Array(points), Value::Int(space), Value::Bool(true)]) => {
                let values = points
                    .values()
                    .iter()
                    .map(|v| {
                        let Value::Vector(p) = v else {
                            return Err(format!("Invalid control point {v:?}"));
                        };
                        local(*p, *space)
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("Spline positions: {e}"))?;
                *component = USplineComponent::from_points(component.transform, &values)
                    .map_err(|e| format!("SetSplinePoints: {e}"))?;
            }
            (
                "SetLocationAtSplinePoint",
                [
                    Value::Int(index),
                    Value::Vector(v),
                    Value::Int(space),
                    Value::Bool(update),
                ],
            ) => {
                let index =
                    usize::try_from(*index).map_err(|e| format!("Spline point index: {e}"))?;
                let p = local(*v, *space).map_err(|e| format!("Point coordinates: {e}"))?;
                component
                    .move_point(index, p, *update)
                    .map_err(|e| format!("Control point: {e}"))?
            }
            ("UpdateSpline", []) => component
                .rebuild()
                .map_err(|e| format!("Commit spline: {e}"))?,
            _ => {
                return Self::query(component, name, args)
                    .map_err(|e| format!("Runtime spline: {e}"));
            }
        }
        Ok(Value::Void)
    }

    /// Retain initial component parameters for scripts that update only one channel.
    pub fn bind_mesh(&mut self, id: i32, mesh: &USplineMeshComponent) {
        self.meshes.insert(id, mesh.clone());
    }

    /// Clear staged and visible overrides while keeping the class bindings.
    pub fn reset(&mut self) {
        self.published.clear();
        self.pending.clear();
        self.runtime.clear();
    }

    /// Dispatch curve queries and stage spline mesh writes until a requested update.
    pub fn invoke(&mut self, id: i32, name: &str, args: &[Value]) -> Option<Result<Value, String>> {
        if let Some(component) = self.runtime.get_mut(&id) {
            return Some(Self::runtime_call(component, name, args));
        }
        if let Some(spline) = self.curves.get(&id) {
            return Some(Self::query(spline, name, args));
        }
        let initial = self.meshes.get(&id)?;
        if !matches!(
            name,
            "SetStartAndEnd"
                | "SetStartScale"
                | "SetEndScale"
                | "SetStartRoll"
                | "SetEndRoll"
                | "SetStartPosition"
                | "SetEndPosition"
                | "SetStartTangent"
                | "SetEndTangent"
                | "SetStartOffset"
                | "SetEndOffset"
                | "SetSplineUpDir"
                | "UpdateMesh"
        ) {
            return None;
        }
        let mut mesh = self.pending.get(&id).unwrap_or(initial).clone();
        Some(Self::apply(&mut mesh, name, args).map(|update| {
            if update {
                self.published.insert(id, mesh.clone());
            }
            self.pending.insert(id, mesh);
            Value::Void
        }))
    }

    /// Convert spline coordinates after evaluating the local reparameterization table.
    fn query(component: &USplineComponent, name: &str, args: &[Value]) -> Result<Value, String> {
        let curves = &component.curves;
        match (name, args) {
            ("GetSplineLength", []) => return Ok(Value::Float(curves.length() as f32)),
            ("GetNumberOfSplinePoints", []) => {
                return i32::try_from(curves.point_count())
                    .map(Value::Int)
                    .map_err(|e| format!("Spline point count: {e}"));
            }
            ("GetInputKeyValueAtDistanceAlongSpline", [Value::Float(d)]) if d.is_finite() => {
                return Ok(Value::Float(curves.input_key(f64::from(*d)) as f32));
            }
            _ => {}
        }
        let [Value::Float(distance), Value::Int(space), rest @ ..] = args else {
            return Err(format!("Invalid spline query {name} {args:?}"));
        };
        let world = match space {
            0 => false,
            1 => true,
            _ => return Err(format!("Unknown spline coordinate space {space}")),
        };
        let pose = component
            .transform_at_distance(f64::from(*distance), world)
            .map_err(|e| format!("Curve {name}: {e}"))?;
        match (name, rest) {
            ("GetLocationAtDistanceAlongSpline", []) => Ok(Value::Vector(pose.translation)),
            ("GetRotationAtDistanceAlongSpline", []) => Ok(Value::Rotator(pose.rotation.rotator())),
            ("GetDirectionAtDistanceAlongSpline", []) => {
                Ok(Value::Vector(pose.rotation.rotate([1., 0., 0.])))
            }
            ("GetUpVectorAtDistanceAlongSpline", []) => {
                Ok(Value::Vector(pose.rotation.rotate([0., 0., 1.])))
            }
            ("GetRightVectorAtDistanceAlongSpline", []) => {
                Ok(Value::Vector(pose.rotation.rotate([0., 1., 0.])))
            }
            ("GetTransformAtDistanceAlongSpline", [Value::Bool(scale)]) => {
                let mut result = pose;
                if !scale {
                    result.scale = if world {
                        component.transform.scale
                    } else {
                        [1.; 3]
                    }
                }
                Ok(Value::Transform(Box::new(result)))
            }
            _ => Err(format!("Unsupported spline query {name} {args:?}")),
        }
    }

    /// Interpret Blueprint endpoint setters and their explicit mesh-update flag.
    fn apply(mesh: &mut USplineMeshComponent, name: &str, args: &[Value]) -> Result<bool, String> {
        if name == "UpdateMesh" && args.is_empty() {
            return Ok(true);
        }
        let Some((Value::Bool(update), values)) = args.split_last() else {
            return Err(format!("Missing update flag on {name}"));
        };
        let i = usize::from(name.starts_with("SetEnd"));
        let p = &mut mesh.params;
        match (name, values) {
            (
                "SetStartAndEnd",
                [
                    Value::Vector(a),
                    Value::Vector(da),
                    Value::Vector(b),
                    Value::Vector(db),
                ],
            ) => {
                p.pos = [Some(*a), Some(*b)];
                p.tangent = [Some(*da), Some(*db)];
            }
            ("SetStartScale" | "SetEndScale", [Value::Vector2(v)]) => p.scale[i] = Some(*v),
            ("SetStartOffset" | "SetEndOffset", [Value::Vector2(v)]) => p.offset[i] = Some(*v),
            ("SetStartRoll" | "SetEndRoll", [Value::Float(v)]) => p.roll[i] = Some(f64::from(*v)),
            ("SetStartTangent" | "SetEndTangent", [Value::Vector(v)]) => p.tangent[i] = Some(*v),
            ("SetStartPosition" | "SetEndPosition", [Value::Vector(v)]) => p.pos[i] = Some(*v),
            ("SetSplineUpDir", [Value::Vector(v)]) => {
                mesh.up = Some(crate::spline_component::unit(*v))
            }
            _ => return Err(format!("Invalid mesh setter {name} {args:?}")),
        }
        Ok(*update)
    }
}
