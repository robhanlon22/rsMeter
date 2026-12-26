"""Print the shared rsAirwindows commit after checking rsMeter's manifest and lockfile."""

import argparse
import re
import tomllib
from pathlib import Path

SUITE = "https://github.com/robhanlon22/rsAirwindows"


def suite_pin(root):
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    direct = set()
    revision = None
    for name, spec in manifest["workspace"]["dependencies"].items():
        if not isinstance(spec, dict):
            spec = {}
        package = spec.get("package", name)
        if not package.startswith("airwindows-") and spec.get("git") != SUITE:
            continue
        if spec.get("git") != SUITE or not re.fullmatch("[0-9a-f]{40}", spec.get("rev", "")):
            raise ValueError(f"Cargo.toml must pin {name} to a full commit of {SUITE}")
        if revision is not None and spec["rev"] != revision:
            raise ValueError(f"Cargo.toml pins {name} to {spec['rev']}, expected {revision}")
        revision = spec["rev"]
        direct.add(package)
    if not direct:
        raise ValueError("Cargo.toml has no rsAirwindows dependencies")

    # Cargo records the requested rev and the resolved commit separately, including
    # for target-specific transitive crates such as airwindows-baseview.
    expected = f"git+{SUITE}?rev={revision}#{revision}"
    lock = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))
    for package in lock["package"]:
        name = package["name"]
        source = package.get("source", "")
        if name.startswith("airwindows-") or source.startswith(f"git+{SUITE}?"):
            if source != expected:
                raise ValueError(f"Cargo.lock must resolve {name} to {expected}")
            direct.discard(name)
    if direct:
        raise ValueError(f"Cargo.lock is missing {', '.join(sorted(direct))}")
    return revision


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expect", help="require this exact rsAirwindows commit after a sync")
    args = parser.parse_args()
    try:
        pin = suite_pin(Path.cwd())
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))
    if args.expect is not None and pin != args.expect:
        parser.error(f"found {pin}, expected {args.expect}")
    print(pin)
