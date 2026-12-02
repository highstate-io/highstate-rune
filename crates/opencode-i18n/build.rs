use std::path::{Path, PathBuf};

fn main() -> std::io::Result<()> {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    println!("cargo:rustc-check-cfg=cfg(bundle_assets)");
    println!("cargo:rerun-if-env-changed=OPENCODE_RUNE_BUNDLE_ASSETS");
    let bundled = std::env::var("OPENCODE_RUNE_BUNDLE_ASSETS").as_deref() == Ok("1") && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if !bundled {
        return rune_i18n::codegen::generate(Path::new("locales"), &out);
    }
    // The macOS bundle embeds English and copies other catalogs beside the executable
    // for build-app.sh to package in Contents/Resources/i18n.
    println!("cargo:rustc-cfg=bundle_assets");
    rune_i18n::codegen::generate_later(Path::new("locales"), &out)?;
    let Some(profile) = out.ancestors().nth(3) else { return Ok(()) };
    let beside = profile.join("i18n");
    std::fs::create_dir_all(&beside)?;
    for entry in std::fs::read_dir(out.join("i18n"))? {
        let entry = entry?;
        std::fs::copy(entry.path(), beside.join(entry.file_name()))?;
    }
    Ok(())
}