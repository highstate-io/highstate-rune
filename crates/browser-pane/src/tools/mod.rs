//! Browser tool helpers shared by the browser pane and Desktop's `experimental.browser` v4
//! RPC executors. They handle accessibility snapshots with sensitive-field redaction,
//! extension-filtered frame trees, bounded diagnostics with header redaction, profiling, and
//! keyboard shortcut checks.

pub mod diagnostics;
pub mod field_value;
pub mod frames;
pub mod keys;
pub mod profiling;
pub mod snapshot;
