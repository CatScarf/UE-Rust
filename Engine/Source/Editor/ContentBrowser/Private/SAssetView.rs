pub struct FAssetView<'a> {
    pub paths: &'a crate::SPathView,
    pub filtered: &'a [usize],
    pub search: &'a slate::SSearchBox,
    pub project: &'a str,
    pub assets: &'a [asset_registry::FAssetData],
    pub selected: Option<usize>,
    pub page: usize,
    pub shapes: bool,
}

impl FAssetView<'_> {
    /// Keep source registry indices stable while matching all whitespace-separated terms.
    pub fn filter(assets: &[asset_registry::FAssetData], query: &str, prefix: &str) -> Vec<usize> {
        let query = query.to_lowercase();
        let terms = query.split_whitespace().collect::<Vec<_>>();
        if terms.is_empty() && prefix.is_empty() {
            return (0..assets.len()).collect();
        }
        assets
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                if !a.package_name.starts_with(prefix) {
                    return None;
                }
                if terms.is_empty() {
                    return Some(i);
                }
                let fields = format!("{} {} {}", a.name, a.package_name, a.class).to_lowercase();
                terms.iter().all(|term| fields.contains(term)).then_some(i)
            })
            .collect()
    }
}
