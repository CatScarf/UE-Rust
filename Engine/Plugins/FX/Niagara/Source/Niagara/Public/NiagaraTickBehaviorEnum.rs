/// Niagara ticking behavior.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraTickBehavior {
    #[default]
    UsePrereqs,
    UseComponentTickGroup,
    ForceTickFirst,
    ForceTickLast,
}
