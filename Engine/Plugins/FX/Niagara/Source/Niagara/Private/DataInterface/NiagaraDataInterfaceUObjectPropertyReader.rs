use hashbrown::HashMap;

/// Source object selection order matching UE `ENDIObjectPropertyReaderSourceMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDIObjectPropertyReaderSourceMode {
    #[default]
    Binding,
    AttachParentActor,
    BindingThenAttachParentActor,
    AttachParent,
    BindingThenAttachParent,
}

/// Property name remap rule matching UE `FNiagaraUObjectPropertyReaderRemap`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraUObjectPropertyReaderRemap {
    pub graph_name: String,
    pub remap_name: String,
}

/// Typed property value pulled from a bound UObject / Actor / Component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FUObjectPropertyValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
}

/// Rigid component transform (location, unit quaternion, scale).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FUObjectTransform {
    pub location: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Default for FUObjectTransform {
    /// Return the identity transform.
    fn default() -> Self {
        Self {
            location: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl FUObjectTransform {
    /// Compute the inverse rigid transform (conjugate quaternion + reciprocal safe scale).
    pub fn inverse(&self) -> Self {
        let inv_scale = [
            if self.scale[0].abs() > 1e-6 {
                1.0 / self.scale[0]
            } else {
                0.0
            },
            if self.scale[1].abs() > 1e-6 {
                1.0 / self.scale[1]
            } else {
                0.0
            },
            if self.scale[2].abs() > 1e-6 {
                1.0 / self.scale[2]
            } else {
                0.0
            },
        ];
        let inv_rot = [
            -self.rotation[0],
            -self.rotation[1],
            -self.rotation[2],
            self.rotation[3],
        ];
        let neg_loc = [-self.location[0], -self.location[1], -self.location[2]];
        let rotated = rotate_vec_by_quat(inv_rot, neg_loc);
        Self {
            location: [
                rotated[0] * inv_scale[0],
                rotated[1] * inv_scale[1],
                rotated[2] * inv_scale[2],
            ],
            rotation: inv_rot,
            scale: inv_scale,
        }
    }
}

/// Rotate a 3D vector `v` by unit quaternion `q = [x, y, z, w]`.
fn rotate_vec_by_quat(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let tx = 2.0 * (q[1] * v[2] - q[2] * v[1]);
    let ty = 2.0 * (q[2] * v[0] - q[0] * v[2]);
    let tz = 2.0 * (q[0] * v[1] - q[1] * v[0]);
    [
        v[0] + q[3] * tx + (q[1] * tz - q[2] * ty),
        v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
        v[2] + q[3] * tz + (q[0] * ty - q[1] * tx),
    ]
}

/// Snapshot of a source UObject's reflected properties and optional scene transform.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FUObjectPropertyBag {
    pub object_name: String,
    pub transform: Option<FUObjectTransform>,
    pub properties: HashMap<String, FUObjectPropertyValue>,
}

impl FUObjectPropertyBag {
    /// Insert or overwrite a typed property in this object bag.
    pub fn set_property(&mut self, name: impl Into<String>, value: FUObjectPropertyValue) {
        self.properties.insert(name.into(), value);
    }
}

/// Available source candidates evaluated according to `ENDIObjectPropertyReaderSourceMode`.
#[derive(Clone, Debug, Default)]
pub struct FUObjectPropertySources<'a> {
    pub binding: Option<&'a FUObjectPropertyBag>,
    pub source_actor: Option<&'a FUObjectPropertyBag>,
    pub attach_parent_actor: Option<&'a FUObjectPropertyBag>,
    pub attach_parent: Option<&'a FUObjectPropertyBag>,
}

/// Niagara Data Interface pulling reflected properties and transforms from UObjects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceUObjectPropertyReader {
    pub source_mode: ENDIObjectPropertyReaderSourceMode,
    pub uobject_parameter_binding: String,
    pub property_remap: Vec<FNiagaraUObjectPropertyReaderRemap>,
    pub source_actor_path: String,
    pub source_actor_component_class: String,
    pub change_id: u32,
}

impl UNiagaraDataInterfaceUObjectPropertyReader {
    /// Add or update a property remap from `graph_name` to `remap_name`.
    pub fn set_property_remap(
        &mut self,
        graph_name: impl Into<String>,
        remap_name: impl Into<String>,
    ) {
        let g = graph_name.into();
        let r = remap_name.into();
        if let Some(existing) = self.property_remap.iter_mut().find(|e| e.graph_name == g) {
            existing.remap_name = r;
        } else {
            self.property_remap
                .push(FNiagaraUObjectPropertyReaderRemap {
                    graph_name: g,
                    remap_name: r,
                });
        }
        self.change_id = self.change_id.wrapping_add(1);
    }

    /// Resolve a graph property name through `property_remap` matching UE `GetRemappedPropertyName`.
    pub fn get_remapped_property_name<'a>(&'a self, in_name: &'a str) -> &'a str {
        for entry in &self.property_remap {
            if entry.graph_name == in_name {
                return &entry.remap_name;
            }
        }
        in_name
    }

    /// Select the active source property bag according to `source_mode`.
    pub fn resolve_source<'a>(
        &self,
        sources: &FUObjectPropertySources<'a>,
    ) -> Option<&'a FUObjectPropertyBag> {
        match self.source_mode {
            ENDIObjectPropertyReaderSourceMode::Binding => sources.binding.or(sources.source_actor),
            ENDIObjectPropertyReaderSourceMode::AttachParentActor => sources.attach_parent_actor,
            ENDIObjectPropertyReaderSourceMode::BindingThenAttachParentActor => sources
                .binding
                .or(sources.source_actor)
                .or(sources.attach_parent_actor),
            ENDIObjectPropertyReaderSourceMode::AttachParent => sources.attach_parent,
            ENDIObjectPropertyReaderSourceMode::BindingThenAttachParent => sources
                .binding
                .or(sources.source_actor)
                .or(sources.attach_parent),
        }
    }

    /// Read a property value by graph name (applying remaps) from the resolved source.
    pub fn read_property(
        &self,
        sources: &FUObjectPropertySources<'_>,
        graph_name: &str,
    ) -> Option<FUObjectPropertyValue> {
        let bag = self.resolve_source(sources)?;
        let actual = self.get_remapped_property_name(graph_name);
        bag.properties.get(actual).copied()
    }

    /// Return the resolved source component transform if present.
    pub fn get_component_transform(
        &self,
        sources: &FUObjectPropertySources<'_>,
    ) -> Option<FUObjectTransform> {
        self.resolve_source(sources)?.transform
    }

    /// Return the inverse of the resolved source component transform if present.
    pub fn get_component_inv_transform(
        &self,
        sources: &FUObjectPropertySources<'_>,
    ) -> Option<FUObjectTransform> {
        self.get_component_transform(sources).map(|t| t.inverse())
    }
}
