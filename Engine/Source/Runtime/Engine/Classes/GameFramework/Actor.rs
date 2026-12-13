#[derive(Debug, Clone, core_uobject_macros::UClass)]
pub struct AActor {
    pub label: String,
    pub location: [f32; 3],
    pub size: [f32; 3],
    pub visible: bool,
}
