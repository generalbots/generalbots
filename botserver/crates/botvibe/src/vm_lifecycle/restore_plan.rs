//! Pure provisioning decisions for an existing VM row (#4470).
//!
//! A later Run reuses the persisted row and container identity. It only starts
//! an existing stopped container; creating a fresh container happens solely
//! when the provider confirms the container is absent.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProvisionStep {
    Create,
    Start,
    ReuseRunning,
}

pub(crate) fn provision_step(container_exists: bool, container_running: bool) -> ProvisionStep {
    if !container_exists {
        ProvisionStep::Create
    } else if !container_running {
        ProvisionStep::Start
    } else {
        ProvisionStep::ReuseRunning
    }
}
