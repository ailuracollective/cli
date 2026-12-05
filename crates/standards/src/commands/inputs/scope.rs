pub use ailura_standard::scope::{DEFAULT_REPO, RefArgs, ScopeArgs};

use crate::application::sources::SourceKind;

pub fn to_source_kind(source: &ailura_standard::domain::source::Source) -> SourceKind {
    match source {
        ailura_standard::domain::source::Source::LatestRelease => SourceKind::LatestRelease,
        ailura_standard::domain::source::Source::Branch => SourceKind::Branch,
        ailura_standard::domain::source::Source::Rev(v) => SourceKind::Rev(v.clone()),
    }
}
