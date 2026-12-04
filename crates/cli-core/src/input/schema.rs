/// The kind of a field. Determines parsing and prompting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Text,
    Boolean,
    Integer,
    Path,
    Secret,
    Select,
    Multiselect,
}

/// A single decision's schema. Built fluently.
#[derive(Debug, Clone)]
pub struct Field {
    pub id: &'static str,
    pub field_type: FieldType,
    pub description: &'static str,
    pub flag: Option<&'static str>,
    pub positional: bool,
    pub alias: Option<&'static str>,
    pub default: Option<String>,
    pub required: bool,
    pub depends_on: &'static [&'static str],
    pub sensitive: bool,
    pub prompt: Option<&'static str>,
    pub negative_flag: Option<&'static str>,
}

impl Field {
    pub fn text(id: &'static str) -> Self {
        Self::new(id, FieldType::Text)
    }
    pub fn boolean(id: &'static str) -> Self {
        Self::new(id, FieldType::Boolean)
    }
    pub fn integer(id: &'static str) -> Self {
        Self::new(id, FieldType::Integer)
    }
    pub fn path(id: &'static str) -> Self {
        Self::new(id, FieldType::Path)
    }
    pub fn secret(id: &'static str) -> Self {
        Self {
            sensitive: true,
            ..Self::new(id, FieldType::Secret)
        }
    }
    pub fn select(id: &'static str) -> Self {
        Self::new(id, FieldType::Select)
    }
    pub fn multiselect(id: &'static str) -> Self {
        Self::new(id, FieldType::Multiselect)
    }

    fn new(id: &'static str, field_type: FieldType) -> Self {
        Self {
            id,
            field_type,
            description: "",
            flag: None,
            positional: false,
            alias: None,
            default: None,
            required: false,
            depends_on: &[],
            sensitive: false,
            prompt: None,
            negative_flag: None,
        }
    }

    pub fn description(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }
    pub fn flag(mut self, flag: &'static str) -> Self {
        self.flag = Some(flag);
        self
    }
    pub fn positional(mut self) -> Self {
        self.positional = true;
        self
    }
    pub fn alias(mut self, alias: &'static str) -> Self {
        self.alias = Some(alias);
        self
    }
    pub fn default(mut self, default: impl Into<String>) -> Self {
        self.default = Some(default.into());
        self
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn depends_on(mut self, deps: &'static [&'static str]) -> Self {
        self.depends_on = deps;
        self
    }
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }
    pub fn prompt(mut self, prompt: &'static str) -> Self {
        self.prompt = Some(prompt);
        self
    }
    pub fn negative_flag(mut self, flag: &'static str) -> Self {
        self.negative_flag = Some(flag);
        self
    }
}
