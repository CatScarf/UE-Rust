use super::{EHomeSection as Page, SHomeScreen};
use slate_core::FText;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EHomeResource {
    Forums,
    Documentation,
    Tutorials,
    Roadmap,
    ReleaseNotes,
}

impl EHomeResource {
    pub(super) const ENTRIES: [Self; 5] = [
        Self::Forums,
        Self::Documentation,
        Self::Tutorials,
        Self::Roadmap,
        Self::ReleaseNotes,
    ];

    /// Resolve the main frame's resource captions and registered icon keys.
    pub(super) fn info(self) -> (&'static str, &'static str) {
        let (key, text, icon) = match self {
            Self::Forums => ("ProjectHomeForumsButton", "Forums", "HomeScreen.Forum"),
            Self::Documentation => (
                "ProjectHomeDocumentation",
                "Documentation",
                "HomeScreen.Documentation",
            ),
            Self::Tutorials => (
                "ProjectHomeTutorialsButton",
                "Tutorials",
                "HomeScreen.Tutorial",
            ),
            Self::Roadmap => ("ProjectHomeRoadmapButton", "Roadmap", "HomeScreen.Roadmap"),
            Self::ReleaseNotes => (
                "ProjectHomeReleaseNotesButton",
                "Release Notes",
                "HomeScreen.ReleaseNotes",
            ),
        };
        (FText::by_key("FMainFrameModule", key, text), icon)
    }

    /// Resolve community and documentation links for the editor culture.
    pub(super) fn url(self) -> String {
        let locale = language();
        match self {
            Self::Forums => format!(
                "https://forums.unrealengine.com/categories?tag=unreal-engine&locale={locale}"
            ),
            Self::Tutorials => format!(
                "https://dev.epicgames.com/community/unreal-engine/learning?locale={locale}"
            ),
            Self::Roadmap => "https://unrealengine.com/roadmap".into(),
            Self::Documentation | Self::ReleaseNotes => {
                let page = if self == Self::Documentation {
                    "documentation"
                } else {
                    "release-notes"
                };
                format!(
                    "https://dev.epicgames.com/documentation/{locale}/unreal-engine/unreal-engine-6-0-{page}"
                )
            }
        }
    }
}

/// Fall back to English when no localization resources are mounted.
fn language() -> &'static str {
    slate_core::FTextLocalizationManager::current().map_or("en", |m| m.culture.name.as_str())
}

impl SHomeScreen {
    /// Route a web section through the system browser when there is no embedded browser.
    pub(super) fn browse(&self, page: Page) -> Result<(), String> {
        let path = match page {
            Page::News => "news",
            Page::GettingStarted => "get-started-with-unreal-engine",
            Page::Samples => "samples",
            Page::Home | Page::Projects | Page::New => return Ok(()),
        };
        Self::launch_url(&format!(
            "https://editor.unrealengine.com/{}/{path}",
            language()
        ))
        .map_err(|e| format!("Open home section: {e}"))
    }

    /// Dispatch a built-in HTTPS link only from an explicit navigation command.
    pub(super) fn launch_url(url: &str) -> Result<(), String> {
        std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Open {url}: {e}"))
    }
}
