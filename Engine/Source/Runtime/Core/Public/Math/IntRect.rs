#[path = "../Serialization/Archive.rs"]
pub mod archive;
#[path = "../../Private/Misc/Base64.rs"]
pub mod base64;
#[path = "../../Private/Math/BasicMathExpressionEvaluator.rs"]
pub mod basic_math;
#[path = "../Containers/BinaryHeap.rs"]
pub mod binary_heap;
#[path = "BoxSphereBounds.rs"]
pub mod box_sphere_bounds;
#[path = "../../Private/Math/BoxSphereBoundsSerialization.rs"]
mod box_sphere_bounds_serialization;
#[path = "../../Private/Math/Color.rs"]
pub mod color;
#[path = "../../Private/Serialization/CompactBinary.rs"]
pub mod compact_binary;
#[path = "../../Private/Misc/ComparisonUtility.rs"]
pub mod comparison_utility;
#[path = "../../Private/Compression/CompressedBuffer.rs"]
pub mod compressed;
#[path = "../../Private/Misc/ConfigCacheIni.rs"]
pub mod config;
#[path = "Float16.rs"]
pub mod float16;
#[path = "IntPoint.rs"]
mod int_point;
#[path = "../../Private/Internationalization/Internationalization.rs"]
pub mod internationalization;
#[path = "../../Private/Misc/Paths.rs"]
pub mod paths;
#[path = "RandomStream.rs"]
pub mod random_stream;
#[path = "SHMath.rs"]
pub mod sh_math;
#[path = "../../Private/Misc/ObjectThumbnail.rs"]
pub mod thumbnail;
#[path = "TransformNonVectorized.rs"]
pub mod transform;
pub use int_point::FIntPoint;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FIntRect {
    pub min: FIntPoint,
    pub max: FIntPoint,
}

impl FIntRect {
    /// Build a rectangle from inclusive minima and exclusive maxima.
    pub const fn new(x: i32, y: i32, right: i32, bottom: i32) -> Self {
        Self {
            min: FIntPoint { x, y },
            max: FIntPoint {
                x: right,
                y: bottom,
            },
        }
    }

    /// Measure the horizontal span.
    pub fn width(self) -> i32 {
        self.max.x - self.min.x
    }

    /// Measure the vertical span.
    pub fn height(self) -> i32 {
        self.max.y - self.min.y
    }

    /// Test a pixel against the half-open bounds.
    pub fn contains(self, p: FIntPoint) -> bool {
        (self.min.x..self.max.x).contains(&p.x) && (self.min.y..self.max.y).contains(&p.y)
    }

    /// Limit this rectangle to another without producing inverted spans.
    pub fn clip(&mut self, other: Self) {
        let x = self.min.x.max(other.min.x);
        let y = self.min.y.max(other.min.y);
        *self = Self::new(
            x,
            y,
            self.max.x.min(other.max.x).max(x),
            self.max.y.min(other.max.y).max(y),
        );
    }
}
