#[path = "../Classes/PaperFlipbook.rs"]
pub mod paper_flipbook;
#[path = "../Classes/PaperFlipbookComponent.rs"]
pub mod paper_flipbook_component;
#[path = "../Classes/PaperSprite.rs"]
pub mod paper_sprite;
#[path = "../Classes/PaperSpriteComponent.rs"]
pub mod paper_sprite_component;

pub use paper_flipbook::{EFlipbookCollisionMode, FPaperFlipbookKeyFrame, UPaperFlipbook};
pub use paper_flipbook_component::UPaperFlipbookComponent;
pub use paper_sprite::{
    DEFAULT_SPRITE_MATERIAL, DUMMY_SPRITE_TEXTURE, ESpritePivotMode, FPaperSpriteSocket,
    UPaperSprite,
};
pub use paper_sprite_component::UPaperSpriteComponent;

pub const PAPER_AXIS_X: [f64; 3] = [1., 0., 0.];
pub const PAPER_AXIS_Y: [f64; 3] = [0., 0., 1.];
pub const PAPER_AXIS_Z: [f64; 3] = [0., -1., 0.];
