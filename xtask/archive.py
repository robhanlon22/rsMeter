"""Archive one platform's validated release without following links or picking up old builds."""

import os
import platform
import tomllib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[1]


def artifacts(system, arch):
    app = {"macos": "rsMeter.app", "windows": "rsMeter.exe", "linux": "rsMeter"}[system]
    paths = [
        app,
        "rsMeter.clap",
        "rsMeter.vst3",
        "INSTALL.txt",
        "LICENSE",
        "THIRD_PARTY.md",
        "DEPENDENCIES.txt",
    ]
    if system == "macos":
        paths.append("rsMeter.component")
        binaries = [
            f"{p}/Contents/MacOS/rsMeter"
            for p in paths
            if p.endswith((".app", ".component", ".clap", ".vst3"))
        ]
        binaries.append("rsMeter.app/Contents/PlugIns/rsMeterAUv3.appex/Contents/MacOS/rsMeterAUv3")
    else:
        vst = f"{arch}-win/rsMeter.vst3" if system == "windows" else f"{arch}-linux/rsMeter.so"
        binaries = [app, "rsMeter.clap", f"rsMeter.vst3/Contents/{vst}"]
    return paths, binaries


def archive(dist, version, system, arch):
    paths, binaries = artifacts(system, arch)
    for name in binaries:
        file = dist / name
        if not file.is_file() or file.stat().st_size == 0:
            raise ValueError(f"Missing or empty binary {file}")
    if system != "windows" and not os.access(dist / binaries[0], os.X_OK):
        raise ValueError("The standalone app is not executable")
    files = []
    for name in paths:
        item = dist / name
        if item.is_symlink() or not item.exists():
            raise ValueError(f"Expected an artifact at {item}")
        for part in sorted(item.rglob("*")) if item.is_dir() else [item]:
            if part.is_symlink():
                raise ValueError(f"Unexpected link at {part}")
            if part.is_file() and part.name != ".DS_Store":
                files.append(part)
    label = f"rsMeter-{version}-{system}-{arch}"
    out = dist / f"{label}.zip"
    if out.is_symlink():
        raise ValueError(f"Refusing to overwrite link at {out}")
    with ZipFile(out, "w", compression=ZIP_DEFLATED) as bundle:
        for file in files:
            bundle.write(file, Path(label) / file.relative_to(dist))
    with ZipFile(out) as bundle:
        bad = bundle.testzip()
        if bad is not None:
            raise ValueError(f"Corrupt ZIP entry {bad}")
    return out


if __name__ == "__main__":
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["workspace"]["package"]["version"]
    system = platform.system().lower().replace("darwin", "macos")
    arch = platform.machine().lower().replace("amd64", "x86_64")
    if system == "linux" and arch == "arm64":
        arch = "aarch64"
    print(archive(ROOT / "dist", version, system, arch))
