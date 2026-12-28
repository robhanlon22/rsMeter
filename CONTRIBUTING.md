# Contributing to rsMeter

You can test the meter’s readings and score without a recording app or
an audio device. Start with the [build tools](README.md#build) and a
full clone. The [reference tests](PORTING.md#verification) read Chris
Johnson’s Meter source from Git history. You can run the recorded tests
from a source release without that history.

```sh
git clone https://github.com/robhanlon22/rsMeter.git
cd rsMeter
cargo test --locked -p rs-meter
```

Run commands in the workspace root. This first test covers measurement,
scoring, transport, and replay without building an editor or loading a
plug-in. The [source map](PORTING.md#where-the-behavior-lives) connects
each part of the port to Chris Johnson’s C++.

To inspect a WAV while developing the app, pass its path as the first
argument. For a file called `mix.wav` in the workspace root, run
`cargo run --locked -p rs-meter-app -- mix.wav`. Replace `mix.wav` with
`--version` to print the build number without opening the editor.

## Check a change

Choose the closest test first, then run the workspace checks.

| Change | Focused check |
| --- | --- |
| Analyzer or score | `cargo test --locked -p rs-meter --test reference` |
| Transport, history, or allocations | `cargo test --locked -p rs-meter --test stream` |
| Sweep geometry and editor state | `cargo test --locked -p rs-meter-plot -p rs-meter-editor` |
| WAV reader | `cargo test --locked -p rs-meter-app` |
| Host integration | [Test the packaged plug-ins](#test-the-packaged-plug-ins) |

```sh
cargo xtask check
cargo xtask test
```

- `check` runs rustfmt and Clippy across workspace targets and features.
  Use `cargo xtask check --format` to apply formatting before Clippy.
- `test` runs the workspace tests and Rustdoc examples. On macOS and Linux
  it also runs the sync tests and builds the C++ reference. Use Python 3.11
  or later and a C++20 compiler. Set `CXX` to select the compiler.
- On Windows the tests use the recorded measurements. In a source archive
  or shallow clone, run `cargo test --locked --workspace --all-features`
  to use those measurements on any platform.

For audio or replay changes, run `cargo bench --locked -p rs-meter --bench meter`
on an idle machine. Compare medians from the same machine. The benchmark
uses nine runs at 48 kHz for 32, 128, 512, and 2,048 stereo pairs per block
in each precision. The replay time covers reading and scoring 5,150 windows
without drawing. The stream tests check allocation counts separately.

The workspace denies unsafe Rust by default. Keep native operations at the
[host boundary](PORTING.md#unsafe-boundaries). Scope each exception with
`#[expect(unsafe_code, reason = "…")]`. Explain why each pointer, lifetime,
and threading assumption holds in a `// SAFETY:` comment next to the block
or implementation. The checks reject undocumented unsafe blocks, implicit
unsafe operations in unsafe functions, and unused exceptions.

## Linux build dependencies

On Ubuntu 24.04, install the compiler tools and libraries for the app,
graphics, and input. You can build without a running display server.

```sh
sudo apt-get update
sudo apt-get install --no-install-recommends build-essential pkg-config \
  libasound2-dev libfontconfig1-dev libx11-xcb-dev libxcb-xkb-dev \
  libxkbcommon-x11-dev libxcb-cursor-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxcb-render0-dev libxcb-shm0-dev libxcb-randr0-dev libxcb-xinput-dev \
  libxkbfile-dev libwayland-dev libvulkan-dev libegl1-mesa-dev libgl1-mesa-dev \
  libudev-dev libssl-dev fonts-dejavu-core
```

For the Linux host checks with a virtual X11 display, software rendering,
and LV2 tools, add these packages.

```sh
sudo apt-get install --no-install-recommends xvfb xauth mesa-vulkan-drivers \
  libgl1-mesa-dri lilv-utils lv2-dev sordi
```

## Build a format

Run `cargo xtask package` for the app and all desktop plug-ins on your
platform. To build a subset, pass one or more format names. Copy the
complete files or bundles listed in [INSTALL.txt](INSTALL.txt).

| Command | Output in `dist/` |
| --- | --- |
| `cargo xtask package app` | Standalone app, including the experimental AUv3 extension on macOS |
| `cargo xtask package clap vst3` | `rsMeter.clap` and `rsMeter.vst3` |
| `cargo xtask package au` | `rsMeter.component` for AUv2 on macOS |
| `cargo xtask package lv2` | `rsMeter.lv2/` with the X11 editor on Linux |

[32-bit hosts](#32-bit-hosts) and [VCV Rack 2](#vcv-rack-2) have separate
builds. If Cargo reports an unknown `xtask` command, make sure you’re in
the source directory and kept the hidden [.cargo/config.toml](.cargo/config.toml)
file when extracting or copying it.

The [Dock icon](xtask/src/macos/icon.rs) belongs to this app. The shared
packager draws it at each size. Xcode 26 or later also builds the adaptive
catalog for [light](app/icon-light.png) and [dark](app/icon-dark.png)
appearances. On macOS, run `cargo test --locked -p xtask the_opening_meets_the_center_seam`
to check the artwork’s bounds and center seam.

## Test the packaged plug-ins

Build the **full desktop set** before running the test host. A single-format
build can leave other plug-ins missing or out of date. The host reads the
app version and loads trusted, locally built plug-ins from `dist/`. It
doesn’t install them or use an audio device.

```sh
cargo xtask package
cargo xtask verify --gui
```

Use `cargo xtask verify` for headless audio and state checks. Add `--debug`
to both commands for a development build under `dist/debug/`. See
[verification](PORTING.md#verification) for the separate AUv3 test, UI
checks, and external validators.

### Linux and LV2

Use `--lv2-info` to check discovery, ports, state, and editor metadata
with Lilv in an isolated search path. The native host tests audio and
state even if you omit this flag. To validate the Turtle files and run
the editors on a private display, use the following commands.

```sh
lv2_validate dist/rsMeter.lv2/*.ttl
xvfb-run -a -s "-noreset -screen 0 1280x800x24" \
  cargo xtask verify --gui --lv2-info
```

The `-noreset` flag keeps X11 alive between plug-ins. For the CI pointer
test, prefix the `xvfb-run` command with `RSAIRWINDOWS_XVFB_DRAG=1`. Use
that setting only inside a private Xvfb session. The test moves the
pointer and clicks **Hold**, **Reset**, the plot, and **Resume**.

## 32-bit hosts

Use an x86-64 machine that can run 32-bit programs. Choose the toolchain
for the host operating system.

On **Windows**, install the x86 MSVC tools and add the Rust target.

```sh
rustup target add i686-pc-windows-msvc
```

On **x86-64 Ubuntu 24.04**, enable i386 packages and install the multilib
linker and 32-bit display libraries alongside the native tools above.

```sh
rustup target add i686-unknown-linux-gnu
sudo dpkg --add-architecture i386
sudo apt-get update
sudo apt-get install --no-install-recommends gcc-multilib \
  libx11-xcb1:i386 libxkbcommon-x11-0:i386 libxcb-cursor0:i386 \
  libxcb-shape0:i386 libxcb-xfixes0:i386 libxcb-randr0:i386 \
  libxcb-xinput0:i386 libxkbfile1:i386 libfontconfig1:i386 libegl1:i386 \
  libegl-mesa0:i386 libgl1:i386 libgl1-mesa-dri:i386 libgles2:i386
```

On either platform, build and test with the same target.

```sh
cargo xtask package --i686
cargo xtask verify --i686 --gui
```

Look for `x86 (32-bit host)` in the validation output. The process loads
CLAP and VST3 from `dist/i686/`, plus LV2 on Linux. VST3 uses
`Contents/x86-win/` or `Contents/i686-linux/`. The app is a separate
64-bit build. Add `--debug` to both commands for `dist/debug/i686/`.
For headless testing omit `--gui`. For LV2 metadata, use
`dist/i686/rsMeter.lv2/*.ttl` and add `--i686` to the Linux verification
command.

## VCV Rack 2

Use Apple silicon or x86-64 Linux, the matching
[Rack SDK](https://vcvrack.com/manual/Building) (CI uses 2.6.6),
GNU Make, a C++17 compiler, jq, rsync, and zstd. On Linux, install the
audio and display libraries listed in the
[Rack setup action](https://github.com/robhanlon22/rsAirwindows/blob/main/.github/actions/setup-rack/action.yml).

Set `RACK_DIR` to the extracted SDK folder containing `plugin.mk`. For
example, with the SDK in `~/Rack-SDK`, run the following commands.

```sh
export RACK_DIR="$HOME/Rack-SDK"
cargo xtask package rack
cargo xtask verify rack
```

`package rack` writes a `.vcvplugin` to `dist/`. `verify rack` checks
that the package matches the staged files and runs
the [SDK host](validation/rack.cpp). To test the panel, set
`RACK_DISPLAY_FONT` to the path of a local TrueType font before verifying.
On headless Linux use `xvfb-run -a cargo xtask verify rack`.
Inspect `rack/build/display.png`. To check the controls in Rack, try the
[example patch](docs/manual/rack.md#polyphony).

## Sync with Airwindows

A change to Chris Johnson’s [Meter](https://github.com/airwindows/Meter)
can affect the readings or the display. To see which Rust modules to
check, replace `BASE` and `CANDIDATE` with the last ported Meter commit
and the proposed Meter commit. Both must be in your local Git history.

```sh
python3 -B .agents/skills/airwindows-meter-sync/scripts/upstream_delta.py BASE CANDIDATE
```

You can update the shared [rsAirwindows](https://github.com/robhanlon22/rsAirwindows)
crates separately. That leaves the C++ reference and recorded measurements
unchanged. The [sync checklist](.agents/skills/airwindows-meter-sync/SKILL.md)
covers both kinds of update.

Record changes to the analyzer, score, display, and adapters in the
[porting notes](PORTING.md). For a behavior change, add a regression test,
update the [changelog](CHANGELOG.md), and revise the
[Meter guide](#edit-the-meter-guide) in the same pull request.

## Documentation and shared crates

This repository publishes the [Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/).
Open `target/doc/rs_meter/index.html` after building it. To reproduce the
Pages checks in a POSIX shell, use Node.js for the last step.

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
mkdir -p target/pages/api
cp site/index.html target/pages/
cp -R target/doc/. target/pages/api/
node site/verify.mjs
```

The [site entry](site/index.html) points to the shared manual. The check
verifies the entry, README links, screenshot URL, and four analyzer API
links against the staged pages.

Pin all rsAirwindows crates in [Cargo.toml](Cargo.toml) to the same full
commit. Refresh `Cargo.lock` and the
[dependency notices](PORTING.md#updating-dependency-notices), then check
each affected format. `cargo tree --locked -p rs-meter --edges normal`
should print only `rs-meter`.

### Edit the Meter guide

The [published manual](https://robhanlon22.github.io/rsAirwindows/meter/)
uses four Markdown files from this repository. Edit the
[sweep and controls](docs/manual/index.md), [setup](docs/manual/start.md),
[Rack patch](docs/manual/rack.md), or [developer guide](docs/manual/developers.md).
Keep the heading IDs and standalone HTML comments. They preserve links
and mark where the shared setup instructions belong.

The [shared manual project](https://github.com/robhanlon22/rsAirwindowsDocs)
selects a released version of rsMeter for the site. You can build, test,
and release rsMeter independently.

To refresh the [screenshot](docs/manual/rsMeter.png), run the editor
host on a Mac with a 2× display.

```sh
mkdir -p target/previews
cargo run --locked -p rs-meter-editor --example host -- target/previews
```

In `target/previews/`, compare `host.png` and `light.png`. Check the four
falling Zero cross traces, rising peaks, striped cursor and score. Copy
the 2,560 × 1,440 images to `docs/manual/rsMeter.png` and
`editor/rsMeter-light.png` respectively. Check the alt text in both
the guide and the [README](README.md).

## Numbered builds

Leave the workspace version at `0.0.0` and the first line of
[INSTALL.txt](INSTALL.txt) at `rsMeter 0`. The release number `N` counts
first-parent commits on this repository’s `main` branch.

| Where to check | Version |
| --- | --- |
| Tag and named source archive | `vN` and `rsMeter-N.tar.gz` |
| Workspace packages and Mac short version | `N.0.0` |
| App, CLAP, VST3, and Mac bundle build | `N` |
| LV2 | `doap:revision` is `N` |
| AUv2 and AUv3 | `N` in the high 16 bits of the component version |
| Rack 2 | `2.N.0` |

Run `cargo xtask release` in a full clone to rehearse the source archive
and check its lockfile. It uses committed `HEAD`, so commit the files you
intend to test first. Native builds and the API documentation job use
`cargo xtask release --stamp` in disposable checkouts to rewrite the
manifest, lockfile, and installation heading in place.

For a local desktop archive, run `cargo xtask archive` after packaging
and verifying the complete optimized set. Use `cargo xtask archive --i686`
for the x86 plug-ins. Each local ZIP includes the installation guide
and notices. The [numbered source release](https://github.com/robhanlon22/rsMeter/releases)
is published separately.

## Submit a pull request

Target `main`. Describe what changes for users, the affected formats, and
the tests you ran. For optional local hooks, set up
[pre-commit](https://pre-commit.com/) with
`pre-commit install --install-hooks --allow-missing-config` and run
`pre-commit run --all-files`.

Merging and publishing require [CodeQL](.github/workflows/codeql.yml)
and `verify`. The [Rust workflow](.github/workflows/rust.yml) checks
workflow pins, lint, release rehearsal, guides, Rustdoc and the workspace
tests. It loads the plug-ins on Linux and Windows at both widths and
checks Rack on 64-bit Linux. Pull requests limited to
[project and guide Markdown](https://github.com/robhanlon22/rsAirwindows/blob/main/.github/workflows/changes.yml)
keep the checks and documentation jobs and skip native builds and workspace
tests. CodeQL also runs weekly.

The [macOS workflow](.github/workflows/macos.yml) reports desktop and
Rack results independently. A missing Mac runner leaves coverage
unconfirmed without blocking a source release. A manual Rust run requires
all three platforms and retains the tested distribution archives.

Every push to `main` runs the complete verification matrix. After the
required checks pass, `cargo xtask release --publish` publishes the
immutable source archive. Pages deploys the Rust API with the same build
number and skips builds superseded by a newer release.

The [guide check](https://github.com/robhanlon22/rsAirwindowsDocs#check-one-product)
uses the shared manual parser. The change filter and Rack SDK setup come
from rsAirwindows. Update the workflow references and their locks together
when those checks change. The Rust dependencies use separate pins.

For workflow changes, install the [lock extension](https://github.com/github/gh-actions-lock)
with `gh extension install github/gh-actions-lock`. Run `gh actions-lock`
and `gh actions-lock --verify`. Review and commit
[actions.lock](.github/workflows/actions.lock) with the workflow.
