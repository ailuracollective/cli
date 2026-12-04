/// Capabilities declared by a planned command. The runtime exposes only the
/// flags/capabilities that are supported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlannedCapabilities {
    pub dry_run: bool,
    pub confirm: bool,
    pub force: bool,
}
