pub use ue_core::internationalization::{FText, FTextLocalizationManager};
#[path = "SlateLayoutTransform.rs"]
mod transform;
pub use transform::FSlateLayoutTransform;
#[path = "../../Private/Styling/AppStyle.rs"]
pub mod app_style;
#[path = "../../Private/Fonts/SlateFontRenderer.rs"]
pub mod font;
#[path = "../../Private/Widgets/SBoxPanel.rs"]
pub mod layout;
#[path = "../../Private/Widgets/SOverlay.rs"]
mod overlay;
pub use overlay::SOverlay;
#[path = "../../Private/Widgets/SWindow.rs"]
mod window;
pub use window::SWindow;
#[path = "../../Private/Styling/StyleColors.rs"]
pub mod style;
#[path = "../../Private/Styling/SlateStyleSet.rs"]
pub mod style_set;
#[path = "../../Private/Rendering/SlateSVGRasterizer.rs"]
mod svg;
pub use ue_core::{FIntPoint as Point, FIntRect as Rect};

pub use ue_core::thumbnail::FObjectThumbnail;
pub type Color = u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EImageChannel {
    #[default]
    Composite,
    Red,
    Green,
    Blue,
    Alpha,
}

impl EImageChannel {
    /// Isolate a source channel as opaque grayscale in the BGRA raster.
    pub fn sample(self, pixel: [u8; 4]) -> [u8; 4] {
        let value = match self {
            Self::Composite => return pixel,
            Self::Red => pixel[2],
            Self::Green => pixel[1],
            Self::Blue => pixel[0],
            Self::Alpha => pixel[3],
        };
        [value, value, value, 255]
    }
}

#[path = "SlateCachedElementData.rs"]
mod cached;
pub use cached::FSlateCachedElementData;

#[derive(PartialEq)]
pub struct FSlateGradientElement {
    pub vertical_stops: bool,
    colors: Vec<ue_core::color::FLinearColor>,
}

impl FSlateGradientElement {
    /// Interpolate equally spaced stops in linear light and premultiply the output.
    pub fn sample(&self, fraction: f32) -> [u8; 4] {
        let last = self.colors.len() - 1;
        let position = fraction.clamp(0., 1.) * last as f32;
        let index = (position as usize).min(last - 1);
        let t = position - index as f32;
        let a = self.colors[index].0;
        let b = self.colors[index + 1].0;
        let mut pixel =
            ue_core::color::FLinearColor(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
                .to_bgra();
        let alpha = u16::from(pixel[3]);
        for c in &mut pixel[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
        pixel
    }
}

pub enum FSlateDrawElement {
    Gradient(Rect, FSlateGradientElement),
    Viewport(Rect),
    Brush(Rect, style_set::FSlateVectorImageBrush, Color),
    Image(Rect, std::sync::Arc<FObjectThumbnail>, EImageChannel),
    Sprite(Rect, std::sync::Arc<FObjectThumbnail>),
    Box(Rect, Color),
    RoundedBox(Rect, Color, f32, u8, [f32; 2]),
    OutlinedBox(Rect, Color, Color, f32, f32),
    Line(Point, Point, Color),
    Text(Point, String, u16, Color),
    Font(Point, String, font::FSlateFontInfo, Color),
    Triangle([Point; 3], Color),
}

impl FSlateDrawElement {
    /// Preserve brush dimensions separately from the vertices snapped to desktop pixels.
    pub fn rounded(rect: Rect, color: Color, radius: u16, opacity: u8) -> Self {
        Self::RoundedBox(
            rect,
            color,
            f32::from(radius),
            opacity,
            [rect.width() as f32, rect.height() as f32],
        )
    }
}

pub struct FSlateWindowElementList {
    translations: std::collections::BTreeMap<usize, [f32; 4]>,
    slot_clips: std::collections::BTreeMap<usize, (Rect, Rect)>,
    clip_bottoms: std::collections::BTreeMap<usize, f32>,
    pub overlay: Option<(usize, Rect, u8)>,
    pub elements: Vec<(Rect, FSlateDrawElement)>,
    pub bounds: Rect,
    pub clip: Rect,
}

impl FSlateWindowElementList {
    /// Record a multicolor gradient with explicit alpha in every stop.
    pub fn gradient(&mut self, rect: Rect, colors: &[Color], vertical_stops: bool) {
        if colors.len() >= 2 {
            let colors = colors
                .iter()
                .map(|c| ue_core::color::FLinearColor::from_bgra(c.to_le_bytes()))
                .collect();
            self.elements.push((
                self.clip,
                FSlateDrawElement::Gradient(
                    rect,
                    FSlateGradientElement {
                        vertical_stops,
                        colors,
                    },
                ),
            ));
        }
    }

    /// Start an empty display list in physical client coordinates.
    pub fn new(width: i32, height: i32) -> Self {
        let bounds = Rect::new(0, 0, width, height);
        Self {
            overlay: None,
            translations: Default::default(),
            slot_clips: Default::default(),
            clip_bottoms: Default::default(),
            elements: Vec::new(),
            bounds,
            clip: bounds,
        }
    }

    /// Intersect a local clipping zone with the client area.
    pub fn set_clip(&mut self, mut rect: Rect) {
        rect.clip(self.bounds);
        self.clip = rect;
    }

    /// Reserve transparent pixels for the scene pass.
    pub fn viewport(&mut self, rect: Rect) {
        self.elements
            .push((self.clip, FSlateDrawElement::Viewport(rect)));
    }

    /// Insert game content immediately above the scene while preserving later editor overlays.
    pub fn viewport_layer(&mut self, rect: Rect, mut layer: Self) -> Result<(), String> {
        if layer.elements.is_empty() {
            return Ok(());
        }
        let index = self
            .elements
            .iter()
            .rposition(
                |(_, element)| matches!(element,FSlateDrawElement::Viewport(view) if *view==rect),
            )
            .ok_or("Missing Slate viewport for game layer")?
            + 1;
        if let Some((first, _, _)) = &mut self.overlay
            && *first >= index
        {
            *first += layer.elements.len()
        }
        Self::insert_offsets(
            &mut self.translations,
            layer.translations,
            index,
            layer.elements.len(),
        );
        Self::insert_offsets(
            &mut self.clip_bottoms,
            layer.clip_bottoms,
            index,
            layer.elements.len(),
        );
        Self::insert_offsets(
            &mut self.slot_clips,
            layer.slot_clips,
            index,
            layer.elements.len(),
        );
        self.elements.splice(index..index, layer.elements.drain(..));
        Ok(())
    }

    /// Keep layout and clipping data attached to their commands when inserting a viewport layer.
    fn insert_offsets<T>(
        dest: &mut std::collections::BTreeMap<usize, T>,
        source: std::collections::BTreeMap<usize, T>,
        at: usize,
        count: usize,
    ) {
        let tail = dest.split_off(&at);
        dest.extend(source.into_iter().map(|(i, v)| (i + at, v)));
        dest.extend(tail.into_iter().map(|(i, v)| (i + count, v)));
    }

    /// Preserve a shared fractional clipping edge while respecting tighter descendant clips.
    pub fn align_clip_bottom(&mut self, start: usize, edge: i32, remainder: f32) {
        if remainder == 0. || edge >= self.bounds.max.y {
            return;
        }
        for (index, (clip, _)) in self.elements.iter().enumerate().skip(start) {
            if clip.max.y == edge {
                self.clip_bottoms.insert(index, remainder);
            }
        }
    }

    /// Submit a masked editor billboard separately from channel-inspection images.
    pub fn sprite(&mut self, rect: Rect, image: std::sync::Arc<FObjectThumbnail>) {
        self.elements
            .push((self.clip, FSlateDrawElement::Sprite(rect, image)));
    }

    /// Reference a native thumbnail while the display list is in flight.
    pub fn image(&mut self, rect: Rect, image: std::sync::Arc<FObjectThumbnail>) {
        self.image_channel(rect, image, EImageChannel::Composite);
    }

    /// Draw a chosen channel without duplicating the source image.
    pub fn image_channel(
        &mut self,
        rect: Rect,
        image: std::sync::Arc<FObjectThumbnail>,
        channel: EImageChannel,
    ) {
        self.elements
            .push((self.clip, FSlateDrawElement::Image(rect, image, channel)));
    }

    /// Append a solid rectangular brush.
    pub fn fill(&mut self, rect: Rect, color: Color) {
        self.elements
            .push((self.clip, FSlateDrawElement::Box(rect, color)));
    }

    /// Fill an overlay image slot and modulate its brush alpha before rasterization.
    pub fn fit_brush(&mut self, start: usize, cell: Rect, opacity: f32) {
        for (_, element) in self.elements.iter_mut().skip(start) {
            if let FSlateDrawElement::Brush(bounds, brush, _) = element {
                *bounds = cell;
                brush.tint[3] = (brush.tint[3] as f32 * opacity.clamp(0., 1.)).round() as u8;
            }
        }
    }

    /// Append a rounded brush with its corner radius in physical pixels.
    pub fn rounded(&mut self, rect: Rect, color: Color, radius: u16) {
        self.rounded_tint(rect, color, radius, 255);
    }

    /// Retain brush opacity independently of the geometric edge coverage.
    pub fn rounded_tint(&mut self, rect: Rect, color: Color, radius: u16, opacity: u8) {
        self.elements.push((
            self.clip,
            FSlateDrawElement::rounded(rect, color, radius, opacity),
        ));
    }

    /// Keep fill and outline together for a single coverage calculation.
    pub fn outlined_box(
        &mut self,
        rect: Rect,
        fill: Color,
        border: Color,
        radius: f32,
        thickness: f32,
    ) {
        self.elements.push((
            self.clip,
            FSlateDrawElement::OutlinedBox(rect, fill, border, radius, thickness),
        ));
    }

    /// Preserve a slot's fractional origin until the window resolves physical geometry.
    pub fn position_elements(&mut self, start: usize, translation: [f32; 2]) {
        if translation != [0., 0.] && start < self.elements.len() {
            for i in start..self.elements.len() {
                let delta = self.translations.entry(i).or_default();
                delta[0] += translation[0];
                delta[1] += translation[1];
            }
        }
    }

    /// Keep both vertical edges of a fractional child until the window resolves its DPI.
    pub fn arrange_vertical(&mut self, start: usize, top: f32, bottom: f32) {
        if top == 0. && bottom == 0. {
            return;
        }
        for index in start..self.elements.len() {
            let delta = self.translations.entry(index).or_default();
            delta[1] += top;
            delta[3] += bottom - top;
        }
    }

    /// Retain the width lost by snapping a slot's two edges independently.
    pub fn arrange_elements(&mut self, start: usize, slot: layout::FArrangedSlot) {
        self.arrange_range(start..self.elements.len(), slot.leading, slot.trailing);
    }

    /// Translate both edges of a previously painted group after measuring its siblings.
    pub fn arrange_range(&mut self, range: std::ops::Range<usize>, leading: f32, trailing: f32) {
        if leading == 0. && trailing == 0. {
            return;
        }
        for i in range.take_while(|&i| i < self.elements.len()) {
            let delta = self.translations.entry(i).or_default();
            delta[0] += leading;
            delta[2] += trailing - leading;
        }
    }

    /// Bind local paint bounds to the same arrangement as the enclosed child geometry.
    pub fn clip_to_slot(&mut self, first: usize, bounds: Rect, parent: Rect) {
        for i in first..self.elements.len() {
            self.slot_clips.insert(i, (bounds, parent));
        }
    }

    /// Keep the label slot separate from the parent scissor until both reach device space.
    pub fn clipped_label(
        &mut self,
        bounds: Rect,
        baseline: i32,
        text: &str,
        info: font::FSlateFontInfo,
        color: Color,
    ) {
        let index = self.elements.len();
        self.slot_clips.insert(index, (bounds, self.clip));
        let mut clip = bounds;
        clip.clip(self.clip);
        self.elements.push((
            clip,
            FSlateDrawElement::Font(
                Point {
                    x: bounds.min.x,
                    y: baseline,
                },
                text.into(),
                info,
                color,
            ),
        ));
    }

    /// Retain a point-sized font until the monitor scale is known.
    pub fn styled_text(
        &mut self,
        pos: Point,
        text: impl Into<String>,
        info: font::FSlateFontInfo,
        color: Color,
    ) {
        self.elements.push((
            self.clip,
            FSlateDrawElement::Font(pos, text.into(), info, color),
        ));
    }

    /// Append a single text run positioned by its baseline.
    pub fn text(&mut self, x: i32, y: i32, text: impl Into<String>, size: u16, color: Color) {
        self.elements.push((
            self.clip,
            FSlateDrawElement::Text(Point { x, y }, text.into(), size, color),
        ));
    }

    /// Append a one-pixel line segment.
    pub fn line(&mut self, x: i32, y: i32, u: i32, v: i32, color: Color) {
        self.elements.push((
            self.clip,
            FSlateDrawElement::Line(Point { x, y }, Point { x: u, y: v }, color),
        ));
    }

    /// Append a filled screen-space triangle.
    pub fn triangle(&mut self, points: [Point; 3], color: Color) {
        self.elements
            .push((self.clip, FSlateDrawElement::Triangle(points, color)));
    }
}
