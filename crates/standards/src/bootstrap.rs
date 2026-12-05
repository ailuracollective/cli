use std::sync::Arc;

use cli_core::{Group, RegistrationError, Registry};

use crate::infrastructure::adoption_gateway::{FsLockWorkspace, FsWorkspace, GitHubSourcePort};
use crate::infrastructure::gateway::DefaultGateway;
use crate::infrastructure::sync_gateway::{FsSyncWorkspace, GhSyncRemote};

/// Registers the Standards command group. Single exported registration function (S1/#24).
pub fn register(registry: &mut Registry) -> Result<(), RegistrationError> {
    register_with_gateway(registry, Arc::new(DefaultGateway))
}

/// Registers Standards with an injected gateway (for tests/DI).
pub fn register_with_gateway(
    registry: &mut Registry,
    gateway: Arc<dyn crate::application::ports::SourcesGateway>,
) -> Result<(), RegistrationError> {
    register_with_deps(
        registry,
        gateway,
        crate::commands::lock::Lock::with_ports(
            Arc::new(FsLockWorkspace),
            Arc::new(GitHubSourcePort),
        ),
        crate::commands::sync::Sync::with_ports(Arc::new(FsSyncWorkspace), Arc::new(GhSyncRemote)),
    )
}

/// Registers Standards with injected dependencies (for tests).
fn register_with_deps(
    registry: &mut Registry,
    gateway: Arc<dyn crate::application::ports::SourcesGateway>,
    lock: crate::commands::lock::Lock,
    sync: crate::commands::sync::Sync,
) -> Result<(), RegistrationError> {
    let mut group = Group::new(
        "standards",
        "Inspect the GitHub standard used across ailuracollective repositories.",
    )
    .with_aliases(&["s"]);
    for arg in crate::commands::inputs::scope::ScopeArgs::group_args() {
        group = group.arg(arg);
    }

    group.register(crate::commands::list::List {
        gateway: gateway.clone(),
    })?;
    group.register(crate::commands::show::Show {
        gateway: gateway.clone(),
    })?;
    group.register(crate::commands::versions::Versions { gateway })?;
    group.register_planned(crate::commands::init::Init::with_ports(
        Arc::new(FsWorkspace),
        Arc::new(GitHubSourcePort),
    ))?;
    group.register_planned(crate::commands::update::Update::with_ports(
        Arc::new(FsWorkspace),
        Arc::new(GitHubSourcePort),
    ))?;
    group.register_planned(lock)?;
    group.register_planned(sync)?;

    registry.register_group(group)?;
    Ok(())
}
