use slate_core::{Color, style::FStyleColors as Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ELogStyle {
    Normal,
    Command,
    Warning,
    Error,
}

impl ELogStyle {
    /// Recognize tracing headers and native output device verbosity without searching the body.
    fn from_header(level: &str, category: &str) -> Self {
        if category == "Cmd" {
            return Self::Command;
        }
        match level.trim_end_matches(':') {
            "ERROR" | "Error" | "Fatal" => Self::Error,
            "WARN" | "Warning" => Self::Warning,
            _ => Self::Normal,
        }
    }

    /// Resolve the same severity colors for rows and filter menu icons.
    pub(super) fn color(self) -> Color {
        match self {
            Self::Normal => Style::FOREGROUND,
            Self::Command => Style::ACCENT_GREEN,
            Self::Warning => Style::WARNING,
            Self::Error => Style::ERROR,
        }
    }
}

pub(super) struct FOutputLogMessage {
    pub raw: String,
    pub category: String,
    pub style: ELogStyle,
    pub folded: String,
    body: usize,
    pub columns: usize,
}

impl FOutputLogMessage {
    /// Separate a tracing timestamp and level from the original category and message.
    pub fn parse(line: &str) -> Self {
        let line = line.replace('\t', "    ");
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        let timestamp =
            first.contains('T') && first.as_bytes().first().is_some_and(u8::is_ascii_digit);
        let candidate = if timestamp {
            words.next().unwrap_or_default()
        } else {
            first
        };
        let traced = matches!(candidate, "TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR");
        let text = if traced {
            line.split_once(candidate)
                .map_or(line.as_str(), |(_, rest)| rest.trim_start())
        } else {
            line.as_str()
        };
        let (category, rest) = text
            .split_once(": ")
            .filter(|(name, _)| !name.contains(char::is_whitespace))
            .unwrap_or(("", text));
        let level = if traced {
            candidate
        } else {
            rest.split_whitespace().next().unwrap_or_default()
        };
        let style = ELogStyle::from_header(level, category);
        let body = line.len() - text.len();
        let columns = text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
        Self {
            category: category.to_owned(),
            style,
            body,
            columns,
            folded: line.to_lowercase(),
            raw: line,
        }
    }

    /// Keep the original trace available for timestamp display.
    pub fn text(&self, timestamps: bool) -> &str {
        if timestamps {
            &self.raw
        } else {
            &self.raw[self.body..]
        }
    }
}

#[derive(Default)]
pub(super) struct FOutputLogFilter {
    pub hidden: Vec<ELogStyle>,
    pub excluded: std::collections::BTreeSet<String>,
    pub terms: Vec<(String, bool)>,
}

impl FOutputLogFilter {
    /// Compile inclusion and exclusion terms once per edit, preserving quoted phrases.
    pub fn search(&mut self, text: &str) {
        self.terms.clear();
        let mut quoted = false;
        let mut word = String::new();
        for ch in text.chars().chain(['\0']) {
            if ch == '"' {
                quoted = !quoted;
            } else if ch == '\0' || (!quoted && ch.is_whitespace()) {
                if !word.is_empty() {
                    let negative = word.starts_with('-') && word.len() > 1;
                    self.terms
                        .push((word[usize::from(negative)..].to_lowercase(), negative));
                    word.clear();
                }
            } else {
                word.push(ch);
            }
        }
    }

    /// Evaluate the active verbosity and category filters before checking search terms.
    pub fn allows(&self, msg: &FOutputLogMessage) -> bool {
        !self.hidden.contains(&msg.style)
            && !self.excluded.contains(&msg.category)
            && self
                .terms
                .iter()
                .all(|(term, exclude)| msg.folded.contains(term) != *exclude)
    }
}
