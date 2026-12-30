//! Graphs: their connected parts, and the minimum cut.
//!
//! Ports the upstream module graph, and what upstream takes from Boost.Graph.

mod components;
mod max_flow;

pub use components::{largest_component, largest_two_edge_component};
pub use max_flow::MaxFlow;
