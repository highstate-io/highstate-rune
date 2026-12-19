#!/usr/bin/env python3
"""Wrap the native executable in an ad-hoc signed Highstate.app."""

from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile
import tomllib

from dependencies import collect

ROOT = Path(__file__).resolve().parents[1]


def bundle(binary):
    source = ROOT / "assets" / "branding" / "icon-512.png"
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    app = ROOT / "dist" / "Highstate.app"
    app.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=app.parent) as tmp:
        contents = Path(tmp) / app.name / "Contents"
        (contents / "MacOS").mkdir(parents=True)
        (contents / "Resources").mkdir()
        collect(contents / "Resources")
        shutil.copy(binary, contents / "MacOS" / "Highstate")
        info = {
            "CFBundleIdentifier": "io.highstate.Designer",
            "CFBundleExecutable": "Highstate",
            "CFBundleName": "Highstate",
            "CFBundleDisplayName": "Highstate",
            "CFBundlePackageType": "APPL",
            "CFBundleVersion": version,
            "CFBundleShortVersionString": version,
            "CFBundleIconFile": "Highstate.icns",
            "NSHighResolutionCapable": True,
            "NSSupportsAutomaticGraphicsSwitching": True,
        }
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        icons = Path(tmp) / "Highstate.iconset"
        icons.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                filename = icons / f"icon_{size}x{size}{suffix}.png"
                subprocess.run(
                    ["sips", "-Z", str(size * scale), source, "--out", filename],
                    check=True, stdout=subprocess.DEVNULL,
                )
        subprocess.run(
            ["iconutil", "-c", "icns", icons, "-o", contents / "Resources" / "Highstate.icns"],
            check=True,
        )
        subprocess.run(["codesign", "--force", "--sign", "-", contents.parent], check=True)
        subprocess.run(["codesign", "--verify", "--strict", contents.parent], check=True)
        if app.exists():
            app.rename(Path(tmp) / "old.app")
        contents.parent.rename(app)
    print(app)


if __name__ == "__main__":
    bundle(Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target" / "release" / "highstate")
