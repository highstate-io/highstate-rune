//! Windows: do not propagate installer-supplied compatibility layers to child processes.
//! Remove DetectorsAppHealth and Installer while preserving user-selected layers.

/// Drops the assistant's layers from this process's environment. First thing in `main`.
pub fn shed() {
    let Some(layers) = std::env::var_os("__COMPAT_LAYER") else { return };
    let layers = layers.to_string_lossy();
    let kept: Vec<&str> = layers.split_whitespace().filter(|layer| !matches!(*layer, "DetectorsAppHealth" | "Installer")).collect();
    if kept.len() == layers.split_whitespace().count() {
        return;
    }
    // This process itself started with the shim engine: a launch trace says so.
    rune::marks::note("compat.layer", "inherited");
    // SAFETY: the first thing `main` does, before any other thread exists.
    #[allow(unsafe_code)]
    unsafe {
        if kept.is_empty() { std::env::remove_var("__COMPAT_LAYER") } else { std::env::set_var("__COMPAT_LAYER", kept.join(" ")) }
    }
}
