pub mod capabilities;
pub mod context;
pub mod contract;
pub mod metadata;

pub use crate::error::CommandResult;
pub use capabilities::PlannedCapabilities;
pub use context::{Clipboard, CommandContext, Services};
pub use contract::Command;
pub use metadata::CommandMetadata;
