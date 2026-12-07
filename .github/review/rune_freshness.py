"""Verify canonical Rune revisions and the age of outstanding imports."""
import re
import subprocess
import sys
import time
from datetime import datetime, timezone

PIN = "docs/upstream-sync/rune.rev"
MAX_AGE = 14 * 24 * 60 * 60
SHA = re.compile(r"[0-9a-f]{40}")
IMPORT_INSTRUCTION = "Open a dedicated Rune import PR before reviewing unrelated Highstate changes."


class FreshnessError(ValueError):
    pass


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def read_pin(revision):
    entry = git("ls-tree", "--full-tree", "--format=%(objectmode) %(objecttype) %(objectname)",
                f"{revision}^{{commit}}", "--", PIN)
    if not entry:
        raise FreshnessError(f"Missing Rune pin at {revision}:{PIN}.")
    mode, kind, oid = entry.split()
    location = f"{revision}:{PIN}"
    if (mode, kind) != ("100644", "blob"):
        raise FreshnessError(f"Invalid Rune pin at {location}: expected a regular non-executable file.")
    invalid_sha = f"Invalid Rune pin at {location}: expected a full lowercase SHA followed by LF."
    if git("cat-file", "-s", oid) != "41":
        raise FreshnessError(invalid_sha)
    data = subprocess.check_output(["git", "cat-file", "blob", oid])
    if not re.fullmatch(rb"[0-9a-f]{40}\n", data):
        raise FreshnessError(invalid_sha)
    pin = data[:-1].decode("ascii")
    kind = subprocess.check_output(["git", "cat-file", "--batch-check=%(objecttype)"], input=data)
    if kind != b"commit\n":
        raise FreshnessError(f"Invalid Rune pin at {location}: {pin} does not name a commit in fetched history.")
    return pin


def require_ancestor(ancestor, descendant, error):
    result = subprocess.run(["git", "merge-base", "--is-ancestor", ancestor, descendant])
    if result.returncode == 1:
        raise FreshnessError(error)
    result.check_returncode()


def trusted_base_pin(base, upstream):
    if not SHA.fullmatch(base) or not SHA.fullmatch(upstream) or git("rev-parse", "--is-shallow-repository") != "false":
        raise FreshnessError("Full trusted base and canonical Rune history are required.")
    pin = read_pin(base)
    require_ancestor(pin, upstream, f"Trusted base {base} pins {pin}, which is not in canonical Rune dev.")
    return pin


def oldest_outstanding(pin, upstream):
    if pin == upstream:
        return None
    # Exclude everything reachable from the pin; only count integrations on
    # upstream's first-parent line. Integration time is the committer date.
    dates = git("log", "--first-parent", "--format=%ct", f"{pin}..{upstream}").splitlines()
    if not dates or not all(re.fullmatch(r"[0-9]+", date) for date in dates):
        raise FreshnessError("Cannot determine outstanding Rune integration dates from upstream history.")
    return min(map(int, dates))


def is_overdue(oldest, now):
    return oldest is not None and now - oldest >= MAX_AGE


def require_freshness(previous, imported, upstream):
    now = int(time.time())
    oldest = oldest_outstanding(previous, upstream)
    if not is_overdue(oldest, now):
        return
    integrated = datetime.fromtimestamp(oldest, timezone.utc).isoformat()
    if imported == previous:
        raise FreshnessError(f"Rune work integrated at {integrated} is overdue. {IMPORT_INSTRUCTION}")
    remaining = oldest_outstanding(imported, upstream)
    if is_overdue(remaining, now):
        raise FreshnessError(f"Rune work integrated at {integrated} is overdue. {IMPORT_INSTRUCTION} "
                             "Advance the Rune pin enough that no outstanding integration is 14 days old.")


if __name__ == "__main__":
    try:
        base, upstream = sys.argv[1:]
        oldest = oldest_outstanding(trusted_base_pin(base, upstream), upstream)
        print("overdue" if is_overdue(oldest, int(time.time())) else "current")
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Rune freshness check failed: {error}") from error
