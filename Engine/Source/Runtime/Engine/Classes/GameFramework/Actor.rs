core_uobject::reflected_struct! {
#[derive(Debug, Clone)]
pub struct AActor {
    pub label:String,
    pub location:[f32;3],
    pub size:[f32;3],
    pub visible:bool,
}
}
