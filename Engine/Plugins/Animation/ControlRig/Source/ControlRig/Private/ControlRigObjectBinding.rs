/// Object binding handle connecting a ControlRig instance to a scene component or skeleton matching UE 6 FControlRigObjectBinding.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigObjectBinding {
    bound_object_id: Option<u64>,
    bound_object_path: String,
    hosting_actor_id: Option<u64>,
    bind_count: u32,
    unbind_count: u32,
}

impl FControlRigObjectBinding {
    /// Bind this ControlRig to a target object ID, path, and optional hosting actor ID.
    pub fn bind_to_object(
        &mut self,
        object_id: u64,
        object_path: impl Into<String>,
        hosting_actor_id: Option<u64>,
    ) {
        self.bound_object_id = Some(object_id);
        self.bound_object_path = object_path.into();
        self.hosting_actor_id = hosting_actor_id;
        self.bind_count = self.bind_count.saturating_add(1);
    }

    /// Unbind from the currently bound object.
    pub fn unbind_from_object(&mut self) {
        if self.bound_object_id.take().is_some() {
            self.bound_object_path.clear();
            self.hosting_actor_id = None;
            self.unbind_count = self.unbind_count.saturating_add(1);
        }
    }

    /// Return true when bound to `object_id`.
    pub fn is_bound_to_object(&self, object_id: u64) -> bool {
        self.bound_object_id == Some(object_id)
    }

    /// Return the currently bound object ID, if any.
    pub fn bound_object_id(&self) -> Option<u64> {
        self.bound_object_id
    }

    /// Return the path of the currently bound object.
    pub fn bound_object_path(&self) -> &str {
        &self.bound_object_path
    }

    /// Return the hosting actor ID if bound to a component owned by an actor.
    pub fn hosting_actor_id(&self) -> Option<u64> {
        self.hosting_actor_id
    }
}
