/// Helper utilities for inspecting Blueprint-derived AI/BT nodes matching UE 6 BlueprintNodeHelpers.
pub struct FBlueprintNodeHelpers;

impl FBlueprintNodeHelpers {
    /// Format a concise `Key=Value` property summary for BT node debug descriptions.
    pub fn describe_property(name: &str, value: &str) -> String {
        format!("{name}: {value}")
    }

    /// Join non-empty property descriptions into a multi-line UE-style summary.
    pub fn collect_property_description(entries: &[(&str, String)]) -> String {
        entries
            .iter()
            .filter(|(_, val)| !val.is_empty())
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
