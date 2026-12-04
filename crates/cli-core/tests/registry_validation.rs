use clap::Args;
use cli_core::{
    Command, CommandContext, CommandMetadata, CommandResult, RegistrationError, Registry,
    RenderOutput,
};
use serde::Serialize;
use std::io;

struct C;
#[derive(Args)]
struct I {}
#[derive(Serialize)]
struct O;
impl RenderOutput for O {
    fn render_human(&self, _: &mut dyn io::Write) -> io::Result<()> {
        Ok(())
    }
}
impl Command for C {
    type Input = I;
    type Output = O;
    fn metadata() -> CommandMetadata {
        CommandMetadata::new("list", "l").with_aliases(&["ls"])
    }
    fn execute(&self, _: I, _: &mut CommandContext<'_>) -> CommandResult<O> {
        Ok(O)
    }
}
struct C2;
impl Command for C2 {
    type Input = I;
    type Output = O;
    fn metadata() -> CommandMetadata {
        CommandMetadata::new("ls", "x")
    }
    fn execute(&self, _: I, _: &mut CommandContext<'_>) -> CommandResult<O> {
        Ok(O)
    }
}

#[test]
fn alias_collision_is_rejected() {
    let mut r = Registry::new("app", "0", "t");
    r.register(C).unwrap();
    let err = match r.register(C2) {
        Ok(_) => panic!("expected collision"),
        Err(e) => e,
    };
    assert!(matches!(
        err,
        RegistrationError::DuplicateName { .. }
            | RegistrationError::NameConflictsWithAlias { .. }
            | RegistrationError::DuplicateAlias { .. }
    ));
}

struct CNi;
impl Command for CNi {
    type Input = I;
    type Output = O;
    fn metadata() -> CommandMetadata {
        CommandMetadata::new("something", "s").with_aliases(&["ni"])
    }
    fn execute(&self, _: I, _: &mut CommandContext<'_>) -> CommandResult<O> {
        Ok(O)
    }
}

#[test]
fn reserved_global_alias_is_rejected() {
    let mut r = Registry::new("app", "0", "t");
    let err = match r.register(CNi) {
        Ok(_) => panic!("expected reserved collision"),
        Err(e) => e,
    };
    assert!(matches!(
        err,
        RegistrationError::NameConflictsWithAlias { .. }
    ));
}
