#[path = "Culture.rs"]
mod culture;
#[path = "FastDecimalFormat.rs"]
mod decimal;
#[path = "TextLocalizationResource.rs"]
mod resource;
pub use culture::FCulture;
pub use resource::FTextLocalizationResource;

#[path = "TextLocalizationManager.rs"]
mod manager;
#[path = "Text.rs"]
mod text;
pub use manager::FTextLocalizationManager;
pub use text::FText;
