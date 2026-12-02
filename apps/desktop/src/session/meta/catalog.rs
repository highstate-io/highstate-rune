//! Row lookup and family costs for a large session catalog.

pub use highstate_runtime::catalog::*;

pub(crate) static CATALOG: highstate_kernel::Slot<Catalog> = highstate_kernel::Slot::new();
