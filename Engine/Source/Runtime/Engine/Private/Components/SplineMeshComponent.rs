use crate::spline_component::components;
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::{archive::FArchive, transform::FVector};

#[derive(Default, Clone, Debug, PartialEq)]
pub struct FSplineMeshParams {
    pub(crate) pos: [Option<FVector>; 2],
    pub(crate) tangent: [Option<FVector>; 2],
    pub(crate) scale: [Option<[f64; 2]>; 2],
    pub(crate) offset: [Option<[f64; 2]>; 2],
    pub(crate) roll: [Option<f64>; 2],
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct USplineMeshComponent {
    pub(crate) params: FSplineMeshParams,
    pub(crate) axis: Option<usize>,
    pub(crate) up: Option<FVector>,
    pub(crate) boundary: [Option<f64>; 2],
    pub(crate) smooth: Option<bool>,
}

impl FSplineMeshParams {
    /// Merge partial spline parameters, retaining inherited values for omitted fields.
    fn apply(&mut self, fields: &[Tag<'_>]) -> Result<(), String> {
        for f in fields {
            let (i, key) = if let Some(k) = f.name.strip_prefix("Start") {
                (0, k)
            } else if let Some(k) = f.name.strip_prefix("End") {
                (1, k)
            } else {
                continue;
            };
            match key {
                "Pos" => self.pos[i] = Some(components(f).map_err(|e| format!("Position: {e}"))?),
                "Tangent" => {
                    self.tangent[i] = Some(components(f).map_err(|e| format!("Tangent: {e}"))?)
                }
                "Scale" => self.scale[i] = Some(components(f).map_err(|e| format!("Scale: {e}"))?),
                "Offset" => {
                    self.offset[i] = Some(components(f).map_err(|e| format!("Offset: {e}"))?)
                }
                "Roll" => {
                    self.roll[i] = Some(components::<1>(f).map_err(|e| format!("Roll: {e}"))?[0])
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl USplineMeshComponent {
    /// Read the component properties without filling absent values before template resolution.
    pub(crate) fn read(pkg: &FPackage, fields: &[Tag<'_>]) -> Result<Self, String> {
        let mut spline = Self::default();
        for f in fields {
            match f.name.as_str() {
                "SplineParams" => {
                    let tags = Tag::fields(
                        &mut FArchive::new(f.data),
                        &pkg.names,
                        pkg.summary.property_version(),
                    )
                    .map_err(|e| format!("Spline parameters: {e}"))?;
                    spline
                        .params
                        .apply(&tags)
                        .map_err(|e| format!("Mesh endpoints: {e}"))?;
                }
                "SplineUpDir" => {
                    spline.up = Some(components(f).map_err(|e| format!("Mesh up: {e}"))?)
                }
                "SplineBoundaryMin" | "SplineBoundaryMax" => {
                    spline.boundary[usize::from(f.name.ends_with("Max"))] =
                        Some(components::<1>(f).map_err(|e| format!("Boundary: {e}"))?[0]);
                }
                "bSmoothInterpRollScale" => spline.smooth = Some(f.flags & 16 != 0),
                "ForwardAxis" => {
                    let name = pkg
                        .names
                        .resolve(&mut FArchive::new(f.data))
                        .map_err(|e| format!("Forward axis: {e}"))?;
                    spline.axis = Some(match name.rsplit("::").next() {
                        Some("X") => 0,
                        Some("Y") => 1,
                        Some("Z") => 2,
                        _ => return Err(format!("Invalid spline axis {name}")),
                    })
                }
                _ => {}
            }
        }
        Ok(spline)
    }

    /// Apply only the template channels that were absent in the placed component.
    pub(crate) fn inherit(&mut self, base: &Self) {
        self.axis = self.axis.or(base.axis);
        self.up = self.up.or(base.up);
        self.smooth = self.smooth.or(base.smooth);
        for i in 0..2 {
            self.boundary[i] = self.boundary[i].or(base.boundary[i]);
            let p = &mut self.params;
            let b = &base.params;
            p.pos[i] = p.pos[i].or(b.pos[i]);
            p.tangent[i] = p.tangent[i].or(b.tangent[i]);
            p.roll[i] = p.roll[i].or(b.roll[i]);
            p.offset[i] = p.offset[i].or(b.offset[i]);
            p.scale[i] = p.scale[i].or(b.scale[i]);
        }
    }
}
