"""Export regular text blobs as inert .txt data, without checking out PR code."""
import json
import os
from contextlib import nullcontext
import subprocess
import sys
from pathlib import Path

revision, destination = sys.argv[1:]
root = Path(destination)
root.mkdir()
entries = subprocess.check_output(["git", "ls-tree", "-rz", revision])
written = {}
# Keep Git paths as bytes until filesystem conversion; never follow tree symlinks
# or submodules. Suffix directories too, avoiding collisions with file names.
with subprocess.Popen(["git", "cat-file", "--batch"], stdin=subprocess.PIPE,
                      stdout=subprocess.PIPE) as blobs:
    for entry in entries.split(b"\0"):
        if not entry:
            continue
        header, name = entry.split(b"\t", 1)
        mode, _, oid = header.split()
        if mode not in (b"100644", b"100755"):
            continue
        parts = os.fsdecode(name).split("/")
        if any(part in ("", ".", "..", ".git") for part in parts):
            raise ValueError("Invalid tree path")
        target = root.joinpath(*(part + ".dir" for part in parts[:-1]), parts[-1] + ".txt")
        if any(len(part) + 4 > 255 for part in name.split(b"/")) or len(bytes(target)) >= 4096:
            target = root / "long-paths" / (oid.decode("ascii") + ".txt")
            with (root / "long-paths.jsonl").open("a") as index:
                print(json.dumps({"path": os.fsdecode(name), "blob": target.name}), file=index)
        if oid in written:
            source = written[oid]
            if source is not None and not target.exists():
                target.parent.mkdir(parents=True, exist_ok=True)
                os.link(source, target)
            continue
        blobs.stdin.write(oid + b"\n")
        blobs.stdin.flush()
        size = int(blobs.stdout.readline().split()[2])
        first = blobs.stdout.read(min(size, 8192))
        remaining = size - len(first)
        destination_file = nullcontext(None)
        written[oid] = None
        if b"\0" not in first:
            target.parent.mkdir(parents=True, exist_ok=True)
            destination_file = target.open("xb")
            written[oid] = target
        with destination_file as file:
            if file:
                file.write(first)
            while remaining:
                chunk = blobs.stdout.read(min(remaining, 65536))
                if not chunk:
                    raise EOFError("Incomplete Git blob")
                if file:
                    file.write(chunk)
                remaining -= len(chunk)
        if blobs.stdout.read(1) != b"\n":
            raise ValueError("Incomplete Git blob")
    blobs.stdin.close()
    if blobs.wait():
        raise RuntimeError("git cat-file failed")
