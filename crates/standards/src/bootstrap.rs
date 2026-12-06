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
        PlannedCommands {
            init: crate::commands::init::Init::with_ports(
                Arc::new(FsWorkspace),
                Arc::new(GitHubSourcePort),
            ),
            update: crate::commands::update::Update::with_ports(
                Arc::new(FsWorkspace),
                Arc::new(GitHubSourcePort),
            ),
            lock: crate::commands::lock::Lock::with_ports(
                Arc::new(FsLockWorkspace),
                Arc::new(GitHubSourcePort),
            ),
            sync: crate::commands::sync::Sync::with_ports(
                Arc::new(FsSyncWorkspace),
                Arc::new(GhSyncRemote),
            ),
        },
    )
}

pub(crate) struct PlannedCommands {
    pub init: crate::commands::init::Init,
    pub update: crate::commands::update::Update,
    pub lock: crate::commands::lock::Lock,
    pub sync: crate::commands::sync::Sync,
}

/// Register the same command types with production or fixture-backed ports.
pub(crate) fn register_with_deps(
    registry: &mut Registry,
    gateway: Arc<dyn crate::application::ports::SourcesGateway>,
    planned: PlannedCommands,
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
    group.register_planned(planned.init)?;
    group.register_planned(planned.update)?;
    group.register_planned(planned.lock)?;
    group.register_planned(planned.sync)?;
    group.register(crate::commands::pr_checks::PrChecks(Box::new(
        crate::infrastructure::pr_checks::GhCheckGateway,
    )))?;

    registry.register_group(group)?;
    Ok(())
}
