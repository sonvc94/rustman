//! k6-style load testing over the same request model and HTTP engine as
//! the API client.
//!
//! * [`config`]: scenario, load profile (constant VUs, shared iterations,
//!   ramping stages), checks and thresholds.
//! * [`runner`]: schedules VUs as tokio tasks; [`RunControl`] stops a run
//!   and exposes live metrics to any thread.
//! * [`metrics`]: HDR-histogram aggregation and the per-second time series.
//! * [`summary`] / [`report`]: end-of-run summary as text, JSON and HTML.
//! * [`cli`]: the headless `rustman run` command.

pub mod cli;
pub mod config;
pub mod metrics;
pub mod report;
pub mod runner;
pub mod summary;

pub use config::*;
pub use metrics::{CheckCount, LatencyStats, TimePoint};
pub use runner::{LoadTest, Phase, RunControl, run};
pub use summary::{LoadSummary, StepSummary, ThresholdResult, fmt_bytes, fmt_ms, fmt_num};

/// Saved load-test runs (newest first) in the data directory.
pub const LOAD_RUNS_FILE: &str = "load_runs.json";
/// Maximum number of saved runs.
pub const LOAD_RUNS_LIMIT: usize = 50;
