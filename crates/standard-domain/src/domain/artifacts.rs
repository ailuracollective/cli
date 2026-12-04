//! Pure artifact changeset model.

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Create,
    Update,
    Unchanged,
    Conflict,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactChange {
    pub path: String,
    pub kind: ChangeKind,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtifactChangeset {
    pub changes: Vec<ArtifactChange>,
}

impl ArtifactChangeset {
    #[allow(dead_code)]
    pub fn compare(
        path: impl Into<String>,
        desired: &[u8],
        existing: Option<&[u8]>,
        force: bool,
    ) -> ArtifactChange {
        let path = path.into();
        let kind = match existing {
            None => ChangeKind::Create,
            Some(current) if current == desired => ChangeKind::Unchanged,
            Some(_) if force => ChangeKind::Update,
            Some(_) => ChangeKind::Conflict,
        };
        ArtifactChange { path, kind }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_reports_expected_kinds() {
        assert_eq!(
            ArtifactChangeset::compare("a", b"x", None, false).kind,
            ChangeKind::Create
        );
        assert_eq!(
            ArtifactChangeset::compare("a", b"x", Some(b"x"), false).kind,
            ChangeKind::Unchanged
        );
        assert_eq!(
            ArtifactChangeset::compare("a", b"x", Some(b"y"), false).kind,
            ChangeKind::Conflict
        );
        assert_eq!(
            ArtifactChangeset::compare("a", b"x", Some(b"y"), true).kind,
            ChangeKind::Update
        );
    }
}
