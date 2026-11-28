//! Unified application controller facade bridging backend services to the Rune UI.

pub mod bridge;
pub mod controller;
pub mod metrics;

#[cfg(test)]
mod tests;

pub use bridge::AppUiBridge;
pub use controller::{AppController, AppEvent, ToastLevel};
pub use metrics::{HostResourceMetrics, HostResourceSampler};
