#[path = "../../Private/UObject/PackageFileSummary.rs"]
pub mod package;
#[path = "../../Private/UObject/PropertyTag.rs"]
pub mod property;
#[path = "../../Private/UObject/ObjectResource.rs"]
pub mod resource;
#[path = "../../Private/UObject/SavePackage2.rs"]
pub mod save;
#[path = "../../Private/UObject/PackageTrailer.rs"]
pub mod trailer;
pub struct FProperty {
    pub name: &'static str,
    pub rust_type: &'static str,
    pub offset: usize,
    pub size: usize,
}

/// Declare a reflected Rust type and derive field metadata from its actual layout.
#[macro_export]
macro_rules! reflected_struct {
    ($(#[$attr:meta])* pub struct $name:ident { $(pub $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$attr])*
        pub struct $name { $(pub $field:$ty),* }
        impl $name {
            pub const TYPE_NAME:&'static str=stringify!($name);
            pub const PROPERTIES:&'static [$crate::FProperty]=&[
                $($crate::FProperty{name:stringify!($field),rust_type:stringify!($ty),
                    offset:std::mem::offset_of!($name,$field),size:std::mem::size_of::<$ty>()}),*
            ];
        }
    };
}
