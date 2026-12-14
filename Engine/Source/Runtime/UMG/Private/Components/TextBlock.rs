use super::widget::FWidgetProperties;
use slate_core::{FSlateWindowElementList, Point, Rect, font};
use ue_core::color::FLinearColor;

pub(super) struct UTextBlock {
    points: u16,
    typeface: font::Typeface,
    color: u32,
    justification: f32,
    shadow: u32,
    offset: [f32; 2],
}

pub(super) struct FTextLayout<'a> {
    info: font::FSlateFontInfo,
    block: &'a UTextBlock,
    scale: f32,
    lines: Vec<(&'a str, i32)>,
    baseline: i32,
    height: i32,
    pub desired: [f32; 2],
}

impl UTextBlock {
    /// Resolve text styling against UTextBlock class defaults.
    pub fn read(fields: &FWidgetProperties<'_>) -> Result<Self, String> {
        let font = fields
            .nested("Font")
            .map_err(|e| format!("Text font: {e}"))?;
        let points = if font
            .field("Size")
            .is_some_and(|v| v.types.first().is_some_and(|kind| kind == "FloatProperty"))
        {
            font.floats("Size", [24.])
                .map_err(|e| format!("Font size: {e}"))?[0]
                .round() as i32
        } else {
            font.int("Size", 24)
                .map_err(|e| format!("Point size: {e}"))?
        };
        let points = u16::try_from(points).map_err(|e| format!("Text size {points}: {e}"))?;
        let typeface = match font
            .name("TypefaceFontName")
            .map_err(|e| format!("Typeface: {e}"))?
            .as_deref()
        {
            Some("Regular" | "Normal") => font::Typeface::Regular,
            Some("Italic") => font::Typeface::Italic,
            Some("Bold") | None => font::Typeface::Bold,
            Some(other) => return Err(format!("Unresolved typeface {other}")),
        };
        let color = fields
            .nested("ColorAndOpacity")
            .map_err(|e| format!("Text palette: {e}"))?
            .floats("SpecifiedColor", [1.; 4])
            .map_err(|e| format!("Text color: {e}"))?;
        let shadow = fields
            .floats("ShadowColorAndOpacity", [0.; 4])
            .map_err(|e| format!("Text shadow: {e}"))?;
        let offset = fields
            .vector("ShadowOffset", [1.; 2])
            .map_err(|e| format!("Shadow offset: {e}"))?;
        let direction = fields
            .name("Justification")
            .map_err(|e| format!("Justification: {e}"))?;
        let justification = match direction.as_deref().and_then(|s| s.rsplit("::").next()) {
            None | Some("Left") => 0.,
            Some("Center") => 0.5,
            Some("Right") => 1.,
            Some(other) => return Err(format!("Unknown justification {other}")),
        };
        Ok(Self {
            points,
            typeface,
            color: u32::from_le_bytes(FLinearColor(color).to_bgra()),
            justification,
            shadow: u32::from_le_bytes(FLinearColor(shadow).to_bgra()),
            offset,
        })
    }

    /// Measure in scaled font pixels before aligning the slot around its pivot.
    pub fn layout<'a>(&'a self, text: &'a str, scale: f32) -> Result<FTextLayout<'a>, String> {
        font::FCompositeFont::initialize().map_err(|e| format!("Game font: {e}"))?;
        let info = font::FSlateFontInfo {
            points: self.points,
            dpi: (96. * scale).round() as u32,
            typeface: self.typeface,
        };
        let mut lines = Vec::new();
        let (mut width, mut height, mut baseline) = (0, 0, 0);
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            let (advance, h, b) =
                font::FSlateFontRenderer::measure(line, info).ok_or("Missing game font metrics")?;
            lines.push((line, advance));
            width = width.max(advance);
            height = h;
            baseline = b;
        }
        let desired = [width as f32, height as f32 * lines.len() as f32];
        Ok(FTextLayout {
            info,
            block: self,
            scale,
            lines,
            baseline,
            height,
            desired,
        })
    }
}

impl FTextLayout<'_> {
    /// Paint shadow and foreground runs at their measured line baselines.
    pub fn paint(self, list: &mut FSlateWindowElementList, rect: Rect) {
        let mut y = rect.min.y + self.baseline;
        for (line, width) in self.lines {
            let x = rect.min.x
                + ((rect.width() - width) as f32 * self.block.justification).round() as i32;
            if self.block.shadow >> 24 != 0 {
                let [dx, dy] = self.block.offset.map(|v| (v * self.scale).round() as i32);
                list.styled_text(
                    Point {
                        x: x + dx,
                        y: y + dy,
                    },
                    line,
                    self.info,
                    self.block.shadow,
                );
            }
            if self.block.color >> 24 != 0 {
                list.styled_text(Point { x, y }, line, self.info, self.block.color)
            }
            y += self.height;
        }
    }
}
