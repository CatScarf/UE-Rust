/// Property handler interface bridging ECS result components to target objects matching UE 6 IPropertyComponentHandler.
pub trait IPropertyComponentHandler {
    /// Apply evaluated scalar `value` onto `object_id` for `property_name`.
    fn dispatch_setter(&mut self, object_id: u64, property_name: &str, value: f64);

    /// Read current scalar property value from `object_id`.
    fn dispatch_getter(&self, object_id: u64, property_name: &str) -> Option<f64>;
}
