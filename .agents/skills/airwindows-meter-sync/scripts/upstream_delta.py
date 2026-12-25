"""Inventory two local Airwindows Meter trees without checking out or running either."""

import argparse
import subprocess
import sys
from pathlib import PurePosixPath

# A single upstream class may map to the analyzer, the display or several host adapters.
PORTS = {
    "PluginProcessor": "meter/src/analyzer.rs, meter/src/stream.rs and the native formats",
    "AirwindowsUI": "meter/src/score.rs and editor/src/plot.rs",
    "PluginEditor": "editor/src/view.rs, editor/src/session.rs and the standalone app",
}


def git(*args):
    return subprocess.check_output(["git", *args], text=True)


def commit(ref):
    return git("rev-parse", "--verify", "--end-of-options", f"{ref}^{{commit}}").strip()


def review(path):
    item = PurePosixPath(path)
    if item.parts[0] == "source":
        return PORTS.get(item.stem, "New or shared source. Check all analysis and display paths")
    if item.parts[0] in ("benchmarks", "tests"):
        return "Regression coverage in meter/tests and validation"
    if (
        item.name in ("LICENSE", "COPYING")
        or item.suffix.lower() in (".md", ".txt")
        and item.name != "CMakeLists.txt"
    ):
        return "Credits, documentation and license notices"
    if item.name in ("CMakeLists.txt", "VERSION", ".gitmodules") or item.parts[0] in (
        "packaging",
        ".github",
    ):
        return "Version, formats, host identities, packaging and CI"
    return "Inspect for changes to dependencies, metadata or the reference generator"


def changes(before, after):
    raw = git("diff", "--no-renames", "--name-status", "-z", before, after, "--")
    fields = raw.rstrip("\0").split("\0") if raw else []
    for status, path in zip(fields[::2], fields[1::2], strict=True):
        yield status, path, review(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", help="last fully ported upstream revision")
    parser.add_argument("candidate", help="upstream revision to inspect")
    args = parser.parse_args()
    before, after = commit(args.base), commit(args.candidate)
    print(f"{before} -> {after}")
    print("Change\tUpstream path\tReview in rsMeter")
    count = 0
    for status, path, target in changes(before, after):
        print(status, repr(path), target, sep="\t")
        count += 1
    print(f"{count} changed paths")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
