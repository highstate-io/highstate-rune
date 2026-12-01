//! Thin native binary entrypoint for Highstate Desktop.
//!
//! All shared application logic lives in [`highstate_desktop`] (`src/lib.rs`) so both the native
//! desktop binary and `apps/web` (`wasm32`) compile the same library target without manifest
//! duplication.

/// Count per-thread allocations over mimalloc for frame diagnostics and benchmarks.
#[cfg(all(not(target_arch = "wasm32"), not(code_layers)))]
#[global_allocator]
static ALLOC: procwatch::alloc::Counting<highstate_desktop::OomGuard<mimalloc::MiMalloc>> =
    procwatch::alloc::Counting::new(highstate_desktop::OomGuard(mimalloc::MiMalloc));

// A macOS build with its code as several libraries (`apps/desktop/layers/layers.txt`): naming them
// makes the exe link them, and the allocator above is the lowest library's (`layers/base.rs`).
#[cfg(code_layers)]
include!("../layers/gen/all.rs");

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    #[cfg(code_layers)]
    opencode_layer_base::on_alloc_failure(highstate_desktop::alloc_failed);
    highstate_desktop::run_native();
}

#[cfg(target_arch = "wasm32")]
fn main() {}
