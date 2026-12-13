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
#[path = "../../Private/Styling/StyleColors.rs"]
pub mod style;
#[path = "../../Private/Styling/SlateStyleSet.rs"]
pub mod style_set;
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

pub enum FSlateDrawElement {
    Viewport(Rect),
    Brush(Rect, style_set::FSlateVectorImageBrush, Color),
    Image(Rect, std::sync::Arc<FObjectThumbnail>, EImageChannel),
    Box(Rect, Color),
    RoundedBox(Rect, Color, u16),
    Line(Point, Point, Color),
    Text(Point, String, u16, Color),
    Font(Point, String, font::FSlateFontInfo, Color),
    Triangle([Point; 3], Color),
}

pub struct FSlateWindowElementList {
    pub elements: Vec<(Rect, FSlateDrawElement)>,
    pub bounds: Rect,
    pub clip: Rect,
}

impl FSlateWindowElementList {
    /// Start an empty display list in physical client coordinates.
    pub fn new(width: i32, height: i32) -> Self {
        let bounds = Rect::new(0, 0, width, height);
        Self {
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

    /// Append a rounded brush with its corner radius in physical pixels.
    pub fn rounded(&mut self, rect: Rect, color: Color, radius: u16) {
        self.elements.push((
            self.clip,
            FSlateDrawElement::RoundedBox(rect, color, radius),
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
