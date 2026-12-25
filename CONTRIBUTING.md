# Contributing to rsMeter

Use a full clone so the original Meter revision is available from Git.
Start with the [platform requirements](README.md#build). The workspace
pins its Rust toolchain. The comparison tools and packaging scripts use
Python 3.11 or later. Linux and macOS also use a C++20 compiler in tests.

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
headless machine, or use `xvfb-run -a -s "-screen 0 1280x800x24" cargo xtask
verify --gui` for X11. See [porting notes](PORTING.md#verification) for the
separate AUv3 host, reference vectors and limits. To archive a verified
build with the installation guide and notices, run `python3 -B xtask/archive.py`.

For local hooks, install [pre-commit](https://pre-commit.com/) and run
`pre-commit install --install-hooks --allow-missing-config`. Use
`pre-commit run --all-files` to check the tree.

## Sync with Airwindows

Use the [Meter sync skill](.agents/skills/airwindows-meter-sync/SKILL.md)
to compare two upstream commits. It maps changed files to the analyzer,
scorer, display and host adapters. Preserve upstream attribution and
explain intentional differences in [PORTING.md](PORTING.md). For behavior
changes, add a regression test and update the [changelog](CHANGELOG.md)
and [manual](site/src/pages/index.astro).

## Build the manual

The [manual](https://robhanlon22.github.io/rsMeter/) uses the rsAirwindows
Astro layout. Use Node.js 26 and npm. The build includes the Rust API,
installation guide and changelog, and checks internal links.

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
cd site
npm ci --ignore-scripts
npm run build
npm run preview
```

Open `/rsMeter/` on the preview server. Check desktop and phone widths,
the keyboard menu, command copying and system theme changes.

The manual pins `css-what` and `css-select` for the SVG optimizer.
Keep the patched [selector parser](https://github.com/advisories/GHSA-4x64-245j-54h4)
and [DOM utilities](https://github.com/advisories/GHSA-42h4-gpjh-8xhf)
when updating Astro. Recheck `npm audit` and the built icons before
removing these overrides.

## Submit a pull request

Target `main`. Describe the affected formats and the checks you ran.
The [Rust workflow](.github/workflows/rust.yml) combines Linux lint, docs,
tests and a packaged X11 run into `verify-linux`. The main branch requires
that check and [CodeQL](.github/workflows/codeql.yml). Windows and macOS
builds run alongside Linux. A manual run requires every platform build.
Successful Linux checks on a push to main publish the manual to GitHub Pages.

When changing Actions, install the [lock extension](https://github.com/github/gh-actions-lock)
with `gh extension install github/gh-actions-lock`. Run `gh actions-lock`
and `gh actions-lock --verify`. Review and commit the updated
[lockfile](.github/workflows/actions.lock) with the workflow.
