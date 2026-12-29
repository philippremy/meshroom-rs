//! Meshroom without its interface: node descriptions, project files, and what a
//! graph computes (cache folders, command lines).
//!
//! Projects and caches are shared with upstream Meshroom, so the unique id of a
//! node has to come out the same, which is why [`python`] exists.

pub mod bundle;
pub mod compute;
pub mod desc;
pub mod downloads;
pub mod edit;
pub mod evaluate;
pub mod expr;
pub mod filter;
pub mod format;
pub mod gstreamer;
pub mod import;
pub mod plugins;
pub mod process;
pub mod project;
pub mod python;
pub mod status;
pub mod templates;

pub use desc::{Registry, builtin};
pub use evaluate::{Context, Evaluation, Node, evaluate};
pub use plugins::registry;
pub use project::Project;
pub use status::{NodeStatus, Status, chunk_file, node_status};
