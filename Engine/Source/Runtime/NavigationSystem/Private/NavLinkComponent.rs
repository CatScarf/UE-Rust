use crate::navigation_system_types::{
    FCompositeNavModifier, FNavBox, FNavLinkOwnerData, FNavigationLink, default_nav_link_processor,
};

/// Primitive component hosting static point-to-point navigation links matching UE 6 UNavLinkComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavLinkComponent {
    pub links: Vec<FNavigationLink>,
}

impl UNavLinkComponent {
    /// Compute local bounding box enclosing all hosted navigation link endpoints.
    pub fn calc_bounds(&self) -> FNavBox {
        let mut b = FNavBox::default();
        for link in &self.links {
            b.contain_point(link.left);
            b.contain_point(link.right);
        }
        b
    }

    /// Export hosted links into `composite` using UE 6 default link normalization.
    pub fn get_navigation_data(
        &self,
        owner: &FNavLinkOwnerData,
        composite: &mut FCompositeNavModifier,
    ) {
        if !self.links.is_empty() {
            default_nav_link_processor(composite, owner, &self.links);
        }
    }
}
