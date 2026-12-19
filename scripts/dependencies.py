#!/usr/bin/env python3
"""Package license notices and web fonts from the locked Cargo sources."""

import json
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]
NOTICES = "THIRD_PARTY_NOTICES.txt"


def collect(destination=None, *, target=None, web_bundle=None):
    if web_bundle is not None:
        target = "wasm32-unknown-unknown"
    cross = target is not None
    if not target:
        version = subprocess.check_output(["rustc", "-vV"], text=True, cwd=ROOT)
        target = next(line.split()[1] for line in version.splitlines() if line.startswith("host:"))
    data = subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version=1", "--filter-platform", target
    ], cwd=ROOT)
    metadata = json.loads(data)
    if destination is None:
        base = Path(metadata["target_directory"])
        destination = (base / target if cross else base) / "release"
    packages = metadata["packages"]

    def path(p):
        return Path(p["manifest_path"]).parent

    rune = next(path(p).parents[1] for p in packages if p["name"] == "rune")
    fonts = next(path(p) / "assets" for p in packages if p["name"] == "rune-text-fonts")
    if web_bundle is not None:
        # Rune resolves full faces relative to import.meta.url after its first frame.
        for weight in ("Regular", "Medium", "SemiBold"):
            shutil.copyfile(fonts / "web" / f"Inter-{weight}.ttf", web_bundle / f"Inter-{weight}.ttf")

    documents = []

    def include(label, file):
        documents.append(f"{label}\n\n{file.read_text(encoding='utf-8').strip()}\n")

    for file in ("LICENSE", "THIRD_PARTY_NOTICES.md", "crates/rune-a11y/THIRD_PARTY_NOTICES.md",
                 "crates/rune-win32/LICENSE-MIT", "crates/rune-svg/LICENSE-BSD-3-CLAUSE",
                 "crates/rune-brotli/LICENSE-MIT", "crates/rune-brotli/LICENSE-BSD-3-CLAUSE"):
        include(f"Rune / {file}", rune / file)
    for font in ("Inter", "IBMPlexMono"):
        include(font, fonts / f"{font}-LICENSE.txt")
    for p in sorted(packages, key=lambda p: p["id"]):
        if not (p["source"] or "").startswith("registry+"):
            continue
        directory = path(p)
        label = f"{p['name']} {p['version']}"
        # The registry dependencies in Cargo.lock all offer MIT; unicode-ident
        # additionally requires the Unicode data notice.
        license_file = next((f for f in directory.glob("LICENSE-MIT*") if f.is_file()), directory / "LICENSE")
        include(label, license_file)
        if (directory / "LICENSE-UNICODE").exists():
            include(label, directory / "LICENSE-UNICODE")
    (destination / NOTICES).write_text("\n---\n\n".join(documents), encoding="utf-8")


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", help="Target triple passed to cargo build")
    collect(target=parser.parse_args().target)
