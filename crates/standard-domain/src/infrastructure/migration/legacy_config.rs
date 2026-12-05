use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, Value, value};


use crate::Error;

/// Accepted names for the per-repository record, first match wins.
pub const FILE_NAMES: [&str; 2] = [".alu.standards.toml", "ailura.standards.toml"];

/// The record that pins the standard version a repository follows.
///
/// Mechanism only: it knows where the document lives and how to read or write a
/// key. The schema — which keys exist, what they mean, their defaults — lives in
/// [`crate::adoption::Adoption`], so a key is understood in exactly one place.
///
/// The document is kept as TOML rather than a parsed struct so keys this binary
/// does not know about yet, and the comments around them, survive a rewrite.
pub struct Config {
    path: PathBuf,
    document: DocumentMut,
    created: bool,
}

impl Config {
    /// Loads the record from `root`, or prepares an empty one when absent.
    pub fn load(root: &Path) -> Result<Self, Error> {
        for name in FILE_NAMES {
            let path = root.join(name);
            if !path.is_file() {
                continue;
            }

            let text = fs::read_to_string(&path)?;
            let document = text.parse::<DocumentMut>().map_err(|err| Error::Config {
                path: path.display().to_string(),
                reason: err.to_string(),
            })?;

            return Ok(Self {
                path,
                document,
                created: false,
            });
        }

        Ok(Self {
            path: root.join(FILE_NAMES[0]),
            document: DocumentMut::new(),
            created: true,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Text at `[section].key`, or at the top-level `key` when `section` is `None`.
    pub fn text(&self, section: Option<&str>, key: &str) -> Option<&str> {
        self.item(section, key).and_then(Item::as_str)
    }

    /// Boolean at `[section].key`.
    pub fn boolean(&self, section: &str, key: &str) -> Option<bool> {
        self.item(Some(section), key).and_then(Item::as_bool)
    }

    /// String array at `[section].key`, empty when absent or not an array.
    pub fn strings(&self, section: &str, key: &str) -> Vec<String> {
        self.item(Some(section), key)
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set(&mut self, key: &str, text: &str) {
        self.set_item(None, key, value(text));
    }

    pub fn set_in(&mut self, section: &str, key: &str, text: &str) {
        self.set_item(Some(section), key, value(text));
    }

    pub fn set_bool(&mut self, section: &str, key: &str, boolean: bool) {
        self.set_item(Some(section), key, value(boolean));
    }

    pub fn set_strings(&mut self, section: &str, key: &str, items: &[String]) {
        let mut array = toml_edit::Array::new();
        for item in items {
            array.push(item.as_str());
        }
        self.set_item(Some(section), key, Item::Value(Value::Array(array)));
    }

    pub fn remove_in(&mut self, section: &str, key: &str) {
        if let Some(table) = self
            .document
            .get_mut(section)
            .and_then(Item::as_table_like_mut)
        {
            table.remove(key);
        }
    }

    pub fn save(&self) -> Result<(), Error> {
        let body = self.document.to_string();
        let contents = if self.created {
            format!(
                "# Applied by ailura; see `ailura standards init`.\n\
                 # This file records how this repository adopts the GitHub standard.\n{body}"
            )
        } else {
            body
        };

        fs::write(&self.path, contents)?;
        Ok(())
    }

    fn item(&self, section: Option<&str>, key: &str) -> Option<&Item> {
        match section {
            None => self.document.get(key),
            Some(section) => self
                .document
                .get(section)
                .and_then(Item::as_table_like)
                .and_then(|table| table.get(key)),
        }
    }

    fn set_item(&mut self, section: Option<&str>, key: &str, item: Item) {
        let table = match section {
            None => self.document.as_table_mut(),
            Some(section) => ensure_table(self.document.as_table_mut(), section),
        };

        // Replacing the whole entry would drop the key's decor (the comment line
        // above it), so an existing key is updated in place and its value decor
        // is carried over.
        if let Some(existing) = table.get_mut(key) {
            let previous = existing.as_value().map(|item| item.decor().clone());
            let mut replacement = item;
            if let (Some(decor), Some(slot)) = (previous, replacement.as_value_mut()) {
                *slot.decor_mut() = decor;
            }
            *existing = replacement;
            return;
        }

        table.insert(key, item);
    }
}

fn ensure_table<'a>(table: &'a mut Table, key: &str) -> &'a mut Table {
    if !table.get(key).is_some_and(Item::is_table) {
        table.insert(key, Item::Table(Table::new()));
    }

    table
        .get_mut(key)
        .and_then(Item::as_table_mut)
        .expect("just inserted")
}
