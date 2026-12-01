#!/usr/bin/env python3
"""Links each code library of a layered macOS build again so that it exports only the names another file takes.

    layers-exports.py <folder of the built exe> <exe>

build-app.sh runs this after cargo when OPENCODE_RUNE_LAYERS=1. Cargo's initial link
reveals which exported symbols the executable and other libraries import. Relink each
library, highest layer first, keeping just those exports so the linker can drop
unreachable code. link-order.sh saves the necessary objects and arguments in
<library>.relink/. The executable does not need to be relinked.

By default the linker exports short aliases (-alias_list), and short_names.py
rewrites the corresponding import names. This reduces the names dyld must traverse.
OPENCODE_RUNE_LAYER_NAMES=long keeps the names as they are.
"""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from short_names import rename_imports  # noqa: E402

DIGITS = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"


def short_name(index):
    """_oc and the index in base 62: unlike any name a compiler makes."""
    text = DIGITS[index % 62]
    while index >= 62:
        index //= 62
        text = DIGITS[index % 62] + text
    return "_oc" + text


TAKES = re.compile(r"\(undefined\) (?:weak )?external (\S+) \(from (libopencode_layer_[a-z0-9]+)\)")


def fail(text):
    sys.exit("layers-exports.py: " + text)


def run(*args, **kwargs):
    done = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, universal_newlines=True, **kwargs)
    if done.returncode:
        fail("%s failed:\n%s" % (" ".join(args[:3]), done.stderr[-3000:]))
    return done.stdout


def takes(path):
    """The names a file takes from each code library."""
    out = {}
    for name, library in TAKES.findall(run("nm", "-m", "-u", path)):
        out.setdefault(library, set()).add(name)
    return out


def exported(path):
    return set(run("nm", "-g", "-U", "-j", path).split())


def main():
    folder, exe = sys.argv[1], sys.argv[2]
    gen = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "layers", "gen")
    with open(os.path.join(gen, "names.txt"), encoding="utf-8") as f:
        names = f.read().split()
    above = [exe]
    for name in reversed(names):
        library = "libopencode_layer_%s" % name
        built = os.path.join(folder, "deps", library + ".dylib")
        kept = built + ".relink"
        if not os.path.isfile(os.path.join(kept, "args")):
            fail("no kept link for %s (link-order.sh writes %s)" % (library, kept))
        wanted = set()
        for path in above:
            wanted |= takes(path).get(library, set())
        before = (os.path.getsize(built), len(exported(built)))
        if not wanted:
            fail("nothing takes a name from %s" % library)
        listed = os.path.join(kept, "exports")
        with open(listed, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(sorted(wanted)) + "\n")
        with open(os.path.join(kept, "args"), encoding="utf-8") as f:
            args = f.read().split("\n")[:-1]
        with open(os.path.join(kept, "cwd"), encoding="utf-8") as f:
            cwd = f.read().strip()
        # rustc's two helper objects: one refers to every name of its own export list (it would keep
        # all the code), the other is the crate metadata the compiler reads, which no launch needs.
        args = [a for a in args if not a.endswith(("-symbols.o", "-rmeta.o"))]
        short = {}
        extra = []
        if os.environ.get("OPENCODE_RUNE_LAYER_NAMES") != "long":
            short = {name: short_name(i) for i, name in enumerate(sorted(wanted))}
            aliases = os.path.join(kept, "aliases")
            with open(aliases, "w", encoding="utf-8", newline="\n") as f:
                f.write("".join("%s %s\n" % pair for pair in sorted(short.items())))
            with open(listed, "w", encoding="utf-8", newline="\n") as f:
                f.write("\n".join(sorted(short.values())) + "\n")
            extra = ["-Wl,-alias_list," + aliases]
            wanted = set(short.values())
        run("cc", *args, "-Wl,-exported_symbols_list," + listed, "-Wl,-dead_strip", *extra, cwd=cwd)
        missing = wanted - exported(built)
        if missing:
            fail("%s lost %d names another file takes, for example %s" % (library, len(missing), sorted(missing)[0]))
        # Cargo's copy beside the exe is a hard link to the file the linker has just replaced.
        beside = os.path.join(folder, library + ".dylib")
        if os.path.exists(beside):
            os.remove(beside)
        run("cp", built, beside)
        print("layers-exports.py: %s: %d -> %d bytes, %d -> %d exported names" % (library, before[0], os.path.getsize(built), before[1], len(wanted)), file=sys.stderr)
        if short:
            for path in above:
                if not takes(path).get(library):
                    continue
                count = rename_imports(path, library + ".dylib", short)
                # The file changed after the linker signed it: an Apple silicon Mac would not run it.
                run("codesign", "--force", "--sign", "-", path)
                print("layers-exports.py: %s: %d names it takes from %s are short now" % (os.path.basename(path), count, library), file=sys.stderr)
                copy = os.path.join(folder, os.path.basename(path))
                if path != exe and os.path.exists(copy):
                    os.remove(copy)
                    run("cp", path, copy)
        above.append(built)


main()
