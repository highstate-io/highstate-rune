"""Trusted Rune integration age and conflict-only review certification."""
import json
import re
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

PIN = "docs/upstream-sync/rune.rev"
MAX_AGE = 14 * 24 * 60 * 60
SHA = re.compile(r"[0-9a-f]{40}")
CERTIFICATION = "I independently verified that this PR contains only Rune merge resolutions."
IMPORT_INSTRUCTION = "Open a separate upstream-only Rune import PR before reviewing Highstate changes."


class FreshnessError(ValueError):
    pass


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def oldest_outstanding(pin, upstream):
    if pin == upstream:
        return None
    # Exclude everything reachable from the pin; only count integrations on
    # upstream's first-parent line. Integration time is the committer date.
    dates = git("log", "--first-parent", "--format=%ct", f"{pin}..{upstream}").splitlines()
    if not dates or not all(re.fullmatch(r"[0-9]+", date) for date in dates):
        raise FreshnessError("Cannot determine outstanding Rune integration dates from upstream history.")
    return min(map(int, dates))


def base_age(base, upstream, *, now=None):
    if now is None:
        now = int(time.time())
    if not SHA.fullmatch(base) or not SHA.fullmatch(upstream) or git("rev-parse", "--is-shallow-repository") != "false":
        raise FreshnessError("Full trusted base and canonical Rune history are required.")
    if git("ls-tree", "--format=%(objectmode)", base, "--", PIN) != "100644":
        raise FreshnessError(f"Trusted base {base} has no regular Rune pin at {PIN}.")
    pin = subprocess.check_output(["git", "show", f"{base}:{PIN}"], text=True).rstrip("\n")
    if not SHA.fullmatch(pin) or git("merge-base", "--all", base, upstream) != pin:
        raise FreshnessError(f"Trusted base {base} does not have verified canonical Rune ancestry for its pin.")
    return oldest_outstanding(pin, upstream), now


def is_overdue(oldest, now):
    return oldest is not None and now - oldest >= MAX_AGE


def require_import_only(base, merge_base, imported, upstream):
    oldest, now = base_age(base, upstream)
    if not is_overdue(oldest, now):
        return False
    integrated = datetime.fromtimestamp(oldest, timezone.utc).isoformat()
    if merge_base != base:
        raise FreshnessError(f"Rune work integrated at {integrated} is overdue. {IMPORT_INSTRUCTION} "
                             "Base the import on current main.")
    remaining = oldest_outstanding(imported, upstream)
    if is_overdue(remaining, now):
        raise FreshnessError(f"Rune work integrated at {integrated} is overdue. {IMPORT_INSTRUCTION} "
                             "Advance the Rune pin enough that no outstanding integration is 14 days old.")
    return True


def certify_conflicts(temp):
    # Called only after the trusted formatter validates both results and
    # produces PASS. Require separate, exact attestations from the two passes.
    for pass_name in ("correctness", "architecture"):
        source = temp / f"{pass_name}.result.json"
        result = json.loads(source.read_text())
        if result["verdict"] != "PASS" or result["report"].splitlines()[0] != CERTIFICATION:
            raise FreshnessError(f"The {pass_name} pass did not certify that this PR contains only Rune merge resolutions.")


if __name__ == "__main__":
    try:
        if sys.argv[1] == "certify-conflicts":
            certify_conflicts(Path(sys.argv[2]))
        else:
            oldest, now = base_age(*sys.argv[1:])
            print("overdue" if is_overdue(oldest, now) else "current")
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"Rune freshness check failed: {error}") from error
