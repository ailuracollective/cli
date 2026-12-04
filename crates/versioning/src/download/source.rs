pub use cli_core::content::source::Source;

pub fn repository_parts(repo: &str) -> Result<(&str, &str), crate::Error> {
    repo.split_once('/')
        .filter(|(owner, name)| {
            !owner.is_empty()
                && owner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !matches!(*name, "" | "." | "..")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
        .ok_or_else(|| crate::Error::Repo { value: repo.into() })
}
