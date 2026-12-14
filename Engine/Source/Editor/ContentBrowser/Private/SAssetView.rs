#[derive(Clone, Copy)]
pub struct SAssetView {
    size: usize,
    zoom: f32,
    pub sources_hidden: bool,
}

impl Default for SAssetView {
    /// Start in the medium thumbnail band at its minimum magnification.
    fn default() -> Self {
        Self {
            size: 2,
            zoom: 0.,
            sources_hidden: false,
        }
    }
}

impl SAssetView {
    const SIZES: [i32; 7] = [64, 80, 96, 112, 128, 136, 160];

    /// Step by category with Shift or adjust the current band's interpolation.
    pub fn zoom(&mut self, steps: f32, shift: bool) {
        if steps == 0. || !steps.is_finite() {
            return;
        }
        let up = steps > 0.;
        let next = self
            .size
            .saturating_add_signed(if up { 1 } else { -1 })
            .min(Self::SIZES.len() - 2);
        if shift {
            self.size = next;
        } else if (up && self.zoom == 1.) || (!up && self.zoom == 0.) {
            if self.size != next {
                self.size = next;
                self.zoom = if up { 0. } else { 1. };
            }
        } else {
            self.zoom = (self.zoom + steps.signum() * 0.4).clamp(0., 1.);
        }
    }

    /// Evaluate the tile dimension in Slate units before monitor scaling.
    pub fn dimension(self) -> i32 {
        let min = Self::SIZES[self.size];
        min + ((Self::SIZES[self.size + 1] - min) as f32 * self.zoom).round() as i32
    }

    /// Reserve a type and name area on all but the tiny tiles.
    pub fn label_height(self) -> i32 {
        if self.size == 0 { 0 } else { 67 }
    }

    /// Use the same row and column strides for layout, wheel scrolling and asset synchronization.
    pub fn stride(self) -> (i32, i32) {
        let size = self.dimension();
        (size + 8, size + self.label_height() + 9)
    }

    /// Limit wrapped names to the number of lines supported by the selected band.
    pub fn name_lines(self) -> usize {
        self.size + 1
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FAssetViewItem {
    Folder(usize),
    Asset(usize),
}

pub struct FAssetView<'a> {
    pub paths: &'a crate::SPathView,
    pub config: &'a crate::FContentBrowserConfig,
    pub filtered: &'a [FAssetViewItem],
    pub search: &'a slate::SSearchBox,
    pub project: &'a str,
    pub assets: &'a [asset_registry::FAssetData],
    pub selected: Option<FAssetViewItem>,
    pub offset: i32,
    pub synced: Option<usize>,
    pub playing: Option<usize>,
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

    /// List immediate children during navigation and search recursively within the active source.
    pub fn filter(
        assets: &[asset_registry::FAssetData],
        query: &str,
        paths: &crate::SPathView,
        recursive: bool,
    ) -> Vec<FAssetViewItem> {
        let query = query.to_lowercase();
        let terms = query.split_whitespace().collect::<Vec<_>>();
        let mut items = Vec::new();
        if terms.is_empty() && !recursive {
            items.extend(paths.children().map(FAssetViewItem::Folder));
        }
        let prefix = match paths.prefix() {
            "" => "/Game/",
            other => other,
        };
        for (i, a) in assets.iter().enumerate() {
            let Some(relative) = a.package_name.strip_prefix(prefix) else {
                continue;
            };
            if !crate::SPathView::visible_package(relative) {
                continue;
            }
            if terms.is_empty() && !recursive {
                if relative.contains('/') {
                    continue;
                }
            } else {
                let fields = format!("{} {} {}", a.name, a.package_name, a.class).to_lowercase();
                if !terms.iter().all(|term| fields.contains(term)) {
                    continue;
                }
            }
            items.push(FAssetViewItem::Asset(i));
        }
        items
    }
}
