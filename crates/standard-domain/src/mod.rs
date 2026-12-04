//! What the standard is, and how a repository adopts and installs it.

pub(crate) mod adoption;
pub(crate) mod catalog;
pub(crate) mod config;
pub(crate) mod engine;
pub use ailura_labels as labels;
pub(crate) mod lockfile;
pub(crate) mod manifest;
pub(crate) mod materialize;
pub(crate) mod overrides;
pub(crate) mod render;
