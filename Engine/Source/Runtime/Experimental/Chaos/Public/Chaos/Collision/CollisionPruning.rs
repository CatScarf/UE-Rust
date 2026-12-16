use crate::contact_point::{EContactPointType, TContactPoint};

/// Prune hidden edge contacts when a face contact exists on the particle.
#[derive(Clone, Copy, Debug, Default)]
pub struct FParticleEdgeCollisionPruner {
    pub particle: usize,
}

impl FParticleEdgeCollisionPruner {
    /// Construct an edge pruner for one particle.
    pub fn new(particle: usize) -> Self {
        Self { particle }
    }

    /// Remove edge-edge contacts hidden by another contact.
    pub fn prune(&self, contacts: &mut Vec<TContactPoint>) {
        let has_face = contacts
            .iter()
            .any(|contact| contact.contact_type != EContactPointType::EdgeEdge);
        if has_face {
            contacts.retain(|contact| contact.contact_type != EContactPointType::EdgeEdge);
        }
    }
}

/// Prune edge contacts along coincident mesh boundaries.
#[derive(Clone, Copy, Debug, Default)]
pub struct FParticleMeshCollisionPruner {
    pub particle: usize,
}

impl FParticleMeshCollisionPruner {
    /// Construct a mesh boundary pruner for one particle.
    pub fn new(particle: usize) -> Self {
        Self { particle }
    }

    /// Remove mesh edge contacts when a face contact exists on the mesh.
    pub fn prune(&self, contacts: &mut Vec<TContactPoint>) {
        let has_face = contacts.iter().any(|contact| {
            contact.face_index >= 0 && contact.contact_type != EContactPointType::EdgeEdge
        });
        if has_face {
            contacts.retain(|contact| {
                contact.contact_type != EContactPointType::EdgeEdge || contact.face_index < 0
            });
        }
    }
}

/// Prune sub-surface edge contacts using an up direction.
#[derive(Clone, Copy, Debug, Default)]
pub struct FParticleSubSurfaceCollisionPruner {
    pub particle: usize,
}

impl FParticleSubSurfaceCollisionPruner {
    /// Construct a sub-surface pruner for one particle.
    pub fn new(particle: usize) -> Self {
        Self { particle }
    }

    /// Remove edge contacts whose normal points along the up vector.
    pub fn prune(&self, up_vector: [f64; 3], contacts: &mut Vec<TContactPoint>) {
        let up_length = up_vector[0].hypot(up_vector[1]).hypot(up_vector[2]);
        if up_length <= 1e-12 {
            return;
        }
        contacts.retain(|contact| {
            if contact.contact_type != EContactPointType::EdgeEdge {
                return true;
            }
            let dot = contact.shape_contact_normal[0] * up_vector[0]
                + contact.shape_contact_normal[1] * up_vector[1]
                + contact.shape_contact_normal[2] * up_vector[2];
            dot.abs() <= 1e-6
        });
    }
}
