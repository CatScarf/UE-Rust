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
    /// Format the result count using the current selection within the filtered view.
    pub fn count_text(&self) -> String {
        let count = self.filtered.len();
        let selected = self.selected.is_some_and(|i| self.filtered.contains(&i));
        let (key, source) = match (count, selected) {
            (1, true) => (
                "AssetCountLabelSingularPlusSelection",
                "1 item ({0} selected)",
            ),
            (1, false) => ("AssetCountLabelSingular", "1 item"),
            (_, true) => (
                "AssetCountLabelPluralPlusSelection",
                "{0} items ({1} selected)",
            ),
            (_, false) => ("AssetCountLabelPlural", "{0} items"),
        };
        slate_core::FText::localized("ContentBrowser", key, source)
            .replace("{0}", &count.to_string())
            .replace("{1}", "1")
    }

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
