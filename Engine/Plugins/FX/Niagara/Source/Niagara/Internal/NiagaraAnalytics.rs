/// Record a Niagara analytics event with arbitrary attributes.
pub fn record_event(_event_name: &str, _attributes: &[(&str, &str)]) {
    // Engine analytics provider is optional; events are dropped when unavailable.
}

/// Record a Niagara analytics event with one string attribute.
pub fn record_event_attribute(event_name: &str, attribute_name: &str, attribute_value: &str) {
    record_event(event_name, &[(attribute_name, attribute_value)]);
}

/// Return whether an asset package belongs to a Niagara plugin.
pub fn is_plugin_asset(package_name: &str) -> bool {
    package_name.starts_with("/Niagara/") || package_name.starts_with("/NiagaraFluids/")
}

/// Return whether a class package belongs to a Niagara plugin.
pub fn is_plugin_class(package_name: &str) -> bool {
    package_name == "/Script/Niagara" || package_name == "/Script/NiagaraFluids"
}
