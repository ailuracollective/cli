use std::sync::Arc;

use cli_core::{Group, RegistrationError, Registry};

use crate::infrastructure::gateway::DefaultGateway;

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
        crate::commands::lock::Lock::new(),
        crate::commands::sync::Sync::new(),
    )
}

/// Registers Standards with injected dependencies (for tests).
pub fn register_with_deps(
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
    for arg in crate::commands::shared::scope::ScopeArgs::group_args() {
        group = group.arg(arg);
    }

    group.register(crate::commands::list::List {
        gateway: gateway.clone(),
    })?;
    group.register(crate::commands::show::Show {
        gateway: gateway.clone(),
    })?;
    group.register(crate::commands::versions::Versions { gateway })?;
    group.register_planned(crate::commands::init::Init::new())?;
    group.register_planned(crate::commands::update::Update::new())?;
    group.register_planned(lock)?;
    group.register_planned(sync)?;

    registry.register_group(group)?;
    Ok(())
}
