# Contributing to rsMeter

Use a full clone so the original Meter revision is available from Git.
Start with the [platform requirements](README.md#build). The workspace
pins its Rust toolchain. The comparison tools use Python 3.11
or later. Linux and macOS also use a C++20 compiler in tests.

## Check a change

```sh
cargo xtask check
cargo xtask test
cargo xtask package
cargo xtask verify --gui
```

The first command checks formatting and Clippy. Use `cargo xtask check --format`
to apply formatting. The tests compare stereo measurements and scores with
Chris Johnson’s original Meter. In a shallow checkout, `cargo test --locked
--workspace --all-features` runs the Rust tests using the recorded fixture.

The workspace denies unsafe code by default. Keep native operations at the
[host boundary](PORTING.md#unsafe-boundaries). Scope any exception to the
smallest relevant item with `#[expect(unsafe_code, reason = "…")]`. Explain
the ownership, lifetime or thread guarantee in a `// SAFETY:` comment at
each block or unsafe implementation. The checks reject undocumented blocks,
implicit unsafe operations inside unsafe functions and unused exceptions.

For changes to the audio loop or editor replay, run
`cargo bench --locked -p rs-meter --bench meter` on an idle machine.
It reports the median of nine runs at 48 kHz for four block sizes and
both sample formats, plus the time to read and score a full history.
Compare builds on the same machine. Timing is separate from the allocation
and correctness tests.

The test host opens the packaged plug-ins from `dist/`. Omit `--gui` on a
headless machine, or use `xvfb-run -a -s "-noreset -screen 0 1280x800x24" cargo xtask
verify --gui` for X11. See [porting notes](PORTING.md#verification) for the
separate AUv3 host, reference vectors and limits. Append `--debug` to both
`package` and `verify` for a faster loop in `dist/debug/`. After checking
a full optimized build, run `cargo xtask archive` to create a platform ZIP
with the installation guide and notices.

On Linux, install `lilv-utils` and add `--lv2-info` to `cargo xtask verify`
to check LV2 discovery, ports and editor metadata in an isolated search
path. The host exercises audio and state even without this option. CI
also checks the generated metadata against the LV2 specifications. With
`lv2-dev` and `sordi` installed, run `lv2_validate dist/rsMeter.lv2/*.ttl`.

For local hooks, install [pre-commit](https://pre-commit.com/) and run
`pre-commit install --install-hooks --allow-missing-config`. Use
`pre-commit run --all-files` to check the tree.

## 32-bit hosts

Use an x86-64 machine that can run 32-bit applications. On Windows, include
the x86 MSVC tools and run `rustup target add i686-pc-windows-msvc`.
On Ubuntu, run `rustup target add i686-unknown-linux-gnu` and follow the
[build-i686 step](.github/workflows/rust.yml) for multilib and the i386
X11, font and graphics libraries.

```sh
cargo xtask package --i686
cargo xtask verify --i686 --gui
cargo xtask archive --i686
```

The validation executable must itself be an x86 process with 32-bit
pointers. It loads the plug-ins in `dist/i686/`. The VST3 bundle uses
`Contents/x86-win/` or `Contents/i686-linux/`. Leave out `--gui` for a
headless run. The i686 ZIP omits the standalone app.

## VCV Rack 2

On Apple silicon or x86-64 Linux, set `RACK_DIR` to an unpacked Rack 2 SDK
(CI uses 2.6.6). Install GNU Make, a C++17 compiler, jq, rsync and zstd.
Use the [rack-linux job](.github/workflows/rust.yml) for Linux system libraries.
Run `cargo xtask package rack`, then `cargo xtask verify rack` for the SDK
host checks. Set `RACK_DISPLAY_FONT` to a local TrueType font before verifying
to exercise the panel on a real OpenGL surface and save `rack/build/display.png`.
On a headless Linux machine use `xvfb-run -a cargo xtask verify rack`.

## Sync with Airwindows

Use the [Meter sync skill](.agents/skills/airwindows-meter-sync/SKILL.md)
to compare two upstream commits. It maps changed files to the analyzer,
scorer, display and host adapters. Preserve upstream attribution and
explain intentional differences in [PORTING.md](PORTING.md). For behavior
changes, add a regression test and update the [changelog](CHANGELOG.md)
and the [rsMeter guide](https://robhanlon22.github.io/rsAirwindows/meter/)
in [rsAirwindows](https://github.com/robhanlon22/rsAirwindows).

## Documentation and shared crates

This repository publishes the [Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/).
Build it locally and open `target/doc/rs_meter/index.html`.

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
```

The [site entry](site/index.html) opens the unified guide. Edit the guide
and its examples in rsAirwindows. The [docs job](.github/workflows/rust.yml)
stages this entry and Rustdoc in `target/pages/`. Run `node site/verify.mjs`
on that output to check the README, guide links and analyzer API offline.

When updating shared Rust code, pin every rsAirwindows dependency in
[Cargo.toml](Cargo.toml) to the same full commit,
refresh the lockfile and [dependency notices](PORTING.md#updating-dependency-notices),
and check each affected format. Keep `cargo tree -p rs-meter --edges normal`
free of UI, SDK and build dependencies.

## Numbered builds

The version in a checkout is `0.0.0` and the installation guide starts
with `rsMeter 0`. Leave both in place. Each push to `main` uses the count
of first-parent commits in this repository as its number N. After
`verify-linux` and CodeQL succeed, CI publishes the immutable tag `vN`,
release notes and `rsMeter-N.tar.gz`. The archive uses Cargo and Mac short
version `N.0.0`. The app, CLAP and VST3 display N. LV2 publishes N as
`doap:revision`. Each Audio Unit stores N in the high 16 bits of its
component version. Rack uses `2.N.0` for SDK major 2.

Run `cargo xtask release` in a full clone to rehearse the archive and
check the lockfile for committed HEAD. Native CI runs `cargo xtask release
--stamp` only in a disposable checkout. This rewrites the manifest,
lockfile and installation guide. Publication with `--publish` requires
the tested push to `main`. To produce downloadable ZIPs and Rack modules, run
the Rust workflow manually. Artifacts expire after seven days.

## Submit a pull request

Target `main`. Describe the affected formats and the checks you ran.
The [Rust workflow](.github/workflows/rust.yml) combines Linux lint, docs,
tests, both X11 host widths and the Rack SDK checks into `verify-linux`.
The main branch requires
that check and [CodeQL](.github/workflows/codeql.yml). Windows and macOS
builds run alongside Linux. A manual run requires every platform build.
On a push to main, GitHub Pages publishes the Rust API after both required
checks pass.

When changing Actions, install the [lock extension](https://github.com/github/gh-actions-lock)
with `gh extension install github/gh-actions-lock`. Run `gh actions-lock`
and `gh actions-lock --verify`. Review and commit the updated
[lockfile](.github/workflows/actions.lock) with the workflow.
