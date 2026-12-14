//! Application discovery and termination.

pub mod icon;
pub mod model;
pub mod safety;
pub mod scan;
pub mod terminate;
pub mod worker;

pub use model::{AppEntry, ScanOptions, TaskItem, TaskKind, TaskOutcome, TaskRequest, WorkerEvent};
pub use worker::WorkerHandle;
#[cfg(test)]
mod tests;
