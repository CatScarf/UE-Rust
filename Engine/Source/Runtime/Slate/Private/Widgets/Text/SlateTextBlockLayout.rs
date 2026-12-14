use slate_core::{FSlateLayoutTransform, font::FSlateFontInfo};

pub struct FSlateTextBlockLayout;

impl FSlateTextBlockLayout {
    /// Prefer path and whitespace breaks, splitting an overlong segment at a scalar boundary.
    pub fn wrap(
        text: &str,
        width: i32,
        transform: FSlateLayoutTransform,
        font: FSlateFontInfo,
    ) -> Vec<&str> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let ends: Vec<_> = paragraph
                .char_indices()
                .map(|(i, ch)| i + ch.len_utf8())
                .collect();
            let mut remaining = ends.as_slice();
            let mut start = 0;
            while !remaining.is_empty() {
                let fits = |end: &usize| {
                    transform
                        .measure(&paragraph[start..*end], font)
                        .is_none_or(|m| m.0 <= width)
                };
                let mut limit = 1;
                while limit < remaining.len() && fits(&remaining[limit - 1]) {
                    limit = (limit * 2).min(remaining.len());
                }
                let count = remaining[..limit].partition_point(fits).max(1);
                let take = if count == remaining.len() {
                    count
                } else {
                    remaining[..count]
                        .iter()
                        .rposition(|&end| {
                            (paragraph[..end].ends_with(char::is_lowercase)
                                && paragraph[end..].starts_with(char::is_uppercase))
                                || paragraph[..end].ends_with(|ch: char| {
                                    ch.is_whitespace() || matches!(ch, '/' | '\\' | '-')
                                })
                        })
                        .map_or(count, |i| i + 1)
                };
                let end = remaining[take - 1];
                lines.push(&paragraph[start..end]);
                remaining = &remaining[take..];
                start = end;
            }
            if paragraph.is_empty() {
                lines.push(paragraph);
            }
        }
        lines
    }
}
