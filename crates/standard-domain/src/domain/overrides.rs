//! Pure label overrides model (data only).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelOverride {
    pub name: String,
    pub field: OverrideField,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideField {
    Color,
    Description,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalConfig {
    pub extensions: Vec<Label>,
    pub overrides: Vec<LabelOverride>,
    pub drops: Vec<String>,
}
