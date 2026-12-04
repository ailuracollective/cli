/// Metadata for a command or group. Names are stable CLI identifiers; aliases are optional.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandMetadata {
    pub name: &'static str,
    pub about: &'static str,
    pub aliases: &'static [&'static str],
}

impl CommandMetadata {
    pub const fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            name,
            about,
            aliases: &[],
        }
    }

    pub const fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
}
