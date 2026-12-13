use std::any::Any;

pub struct FProperty {
    pub name: &'static str,
    pub rust_type: &'static str,
    pub offset: usize,
    pub size: usize,
    pub read: fn(&dyn Any) -> Option<&dyn Any>,
    pub write: fn(&mut dyn Any) -> Option<&mut dyn Any>,
}

impl FProperty {
    /// Borrow a field only when both the object and field types agree.
    pub fn get<'a, T: Any>(&self, owner: &'a dyn Any) -> Option<&'a T> {
        (self.read)(owner)?.downcast_ref()
    }

    /// Mutate a reflected value through its typed borrow without pointer arithmetic.
    pub fn get_mut<'a, T: Any>(&self, owner: &'a mut dyn Any) -> Option<&'a mut T> {
        (self.write)(owner)?.downcast_mut()
    }
}

pub struct UStruct {
    pub name: &'static str,
    pub size: usize,
    pub alignment: usize,
    pub properties: &'static [FProperty],
}

impl UStruct {
    /// Resolve a property using Unreal's case-insensitive field names.
    pub fn find_property_by_name(&self, name: &str) -> Option<&FProperty> {
        self.properties
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }
}

pub struct UClass {
    pub structure: &'static UStruct,
    pub is_instance: fn(&dyn Any) -> bool,
}

pub trait StaticStruct {
    const STRUCT: &'static UStruct;
}

pub trait StaticClass: StaticStruct {
    const CLASS: &'static UClass;
}
