#!/usr/bin/env python3
"""Build a relocatable Highstate PWA with Rust, wasm-bindgen and Python 3.11+."""

import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

from dependencies import collect

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "web"
TARGET = "wasm32-unknown-unknown"


def inventory(directory):
    assets = {}
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            digest = hashlib.sha256(path.read_bytes()).digest()
            assets[path.relative_to(directory).as_posix()] = "sha256-" + base64.b64encode(digest).decode()
    return json.dumps(assets, separators=(",", ":"))


def package(wasm, output):
    bundle = output / "pkg"
    subprocess.run([
        "wasm-bindgen", "--target", "web", "--no-typescript", "--remove-name-section",
        "--out-dir", bundle, "--out-name", "highstate", wasm,
    ], check=True)
    collect(output, web_bundle=bundle)
    # Give the JS, its imports, the fonts and the wasm one cache-safe URL prefix.
    name = "pkg-" + hashlib.sha256(inventory(bundle).encode()).hexdigest()[:16]
    bundle.rename(output / name)
    html = (WEB / "index.html").read_text().replace("__BUNDLE__", name)
    (output / "index.html").write_text(html)
    shutil.copyfile(WEB / "manifest.webmanifest", output / "manifest.webmanifest")
    for image in ("highstate-splash.png", "icon-192.png", "icon-512.png"):
        shutil.copyfile(ROOT / "assets" / "branding" / image, output / image)

    worker = (WEB / "sw.js").read_text().replace("__ASSETS__", inventory(output))
    version = hashlib.sha256(worker.encode()).hexdigest()
    (output / "sw.js").write_text(worker.replace("__VERSION__", version))
    print(f"Highstate web: {version}")


def main():
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    version = next(p["version"] for p in lock["package"] if p["name"] == "wasm-bindgen")
    if not shutil.which("wasm-bindgen") or subprocess.check_output(
        ["wasm-bindgen", "--version"], text=True
    ).strip() != f"wasm-bindgen {version}":
        raise SystemExit(f"Run: cargo install wasm-bindgen-cli --version {version} --locked")

    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version=1", "--no-deps"], cwd=ROOT
    )
    target_dir = Path(json.loads(metadata)["target_directory"])
    # Only the browser needs a cdylib. Desktop builds link the normal Rust library.
    subprocess.run(
        ["cargo", "rustc", "--locked", "--release", "--lib", "--crate-type=cdylib", "--target", TARGET],
        cwd=ROOT, check=True,
    )
    wasm = target_dir / TARGET / "release" / "highstate.wasm"
    destination = ROOT / "dist" / "web"
    destination.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
        stage = Path(tmp) / "web"
        stage.mkdir()
        package(wasm, stage)
        if destination.exists():
            destination.rename(Path(tmp) / "old")
        stage.rename(destination)
    print(f"Serve {destination} at localhost or over HTTPS.")


if __name__ == "__main__":
    main()
