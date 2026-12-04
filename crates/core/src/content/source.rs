/// Which version of a remote resource to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The latest published release, resolved on the remote.
    LatestRelease,
    /// The current state of the repository's default branch.
    Branch,
    /// An explicit tag or commit.
    Rev(String),
}

impl Source {
    /// A branch moves, so it must be fetched again on every run.
    pub fn is_mutable(&self) -> bool {
        matches!(self, Self::Branch)
    }
}
