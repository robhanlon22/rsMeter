---
name: airwindows-meter-sync
description: Sync rsMeter with Chris Johnson’s airwindows/Meter and the shared Rust crates from robhanlon22/rsAirwindows. Use for full syncs, read-only audits, selected Meter backports, or rsAirwindows dependency updates.
---

# Sync rsMeter

By default, “sync rsMeter” checks both sources. Honor requests for just one
source, a revision range, or a selected backport. Run commands from the
rsMeter root with Python 3.11 or later.

| Source | Baseline in rsMeter | What to update |
| --- | --- | --- |
| [airwindows/Meter](https://github.com/airwindows/Meter) | `REV` in [validation/reference.py](../../../validation/reference.py) | Analyzer, score, display, and C++ reference |
| [robhanlon22/rsAirwindows](https://github.com/robhanlon22/rsAirwindows) | Git revisions in [Cargo.toml](../../../Cargo.toml) and [Cargo.lock](../../../Cargo.lock) | Shared crates and their callers in rsMeter |

Compare each baseline with a commit from **the same repository**. Capture
the requested candidates before editing. If one source is current, continue
with the other. For a read-only audit, report each range, affected callers,
and suggested tests, then stop. Skip commits and releases for a no-op.

For changes, start a clean branch from rsMeter’s latest `origin/main` and
recheck the applicable baselines. When both sources advance, preserve
Meter history first, then commit the port and dependency changes separately.

## Compare Meter

Cross-check `REV` against the source links in [PORTING.md](../../../PORTING.md).
For the latest Meter, capture `FETCH_HEAD` immediately. The inventory also
works offline with two local commits.

```sh
meter_base=$(sed -n 's/^REV = "\([a-f0-9]*\)"$/\1/p' validation/reference.py)
git fetch --no-tags https://github.com/airwindows/Meter.git HEAD &&
meter_head=$(git rev-parse --verify 'FETCH_HEAD^{commit}') &&
python3 -B .agents/skills/airwindows-meter-sync/scripts/upstream_delta.py "$meter_base" "$meter_head"
git log --oneline "$meter_base..$meter_head"
git diff --no-renames "$meter_base" "$meter_head" -- source tests VERSION CMakeLists.txt
```

Inspect all inventoried paths, including additions, removals, renames,
headers, packaging, licenses, and docs. Check that the baseline belongs to
rsMeter’s history and that the candidate descends from it. Investigate a
divergent history or a missing baseline before advancing either pin.

## Compare rsAirwindows

[Check the pin](scripts/suite_pin.py) before changing it. The helper reads
every shared workspace dependency and checks the requested and resolved
commits in the lockfile, including transitive crates such as
`airwindows-baseview`. Investigate any split or stale pins first.

Use a temporary bare clone for public `main`. Remove it when finished, even
on failure. For an offline comparison, set `suite` to an existing repository
and resolve the two commits there. Leave existing checkouts untouched.

```sh
suite_base=$(python3 -B .agents/skills/airwindows-meter-sync/scripts/suite_pin.py) &&
suite=$(mktemp -d) &&
git clone --bare --single-branch --branch main --no-tags --filter=tree:0 \
  https://github.com/robhanlon22/rsAirwindows.git "$suite" &&
suite_head=$(git -C "$suite" rev-parse --verify 'refs/heads/main^{commit}') &&
git -C "$suite" merge-base --is-ancestor "$suite_base" "$suite_head" &&
git -C "$suite" log --oneline "$suite_base..$suite_head"
```

Inspect the shared crates and workspace dependencies at both commits.
Follow any moved paths or new dependencies through the manifests. For a
selected update, verify the candidate is on public `main`.

```sh
git -C "$suite" diff --no-renames "$suite_base" "$suite_head" -- \
  Cargo.toml Cargo.lock rust-toolchain.toml build host-kit packaging/core gpui \
  au/core auv3/core clap/core lv2/core vst3/core
```

Review the [shared boundaries](../../../PORTING.md#unsafe-boundaries) and
feature flags in the consuming crates. Catalog and effect changes generally
stay in the suite.

## Port Meter changes

For a **full Meter sync**, skip the merge if `meter_head` is already an
ancestor of `HEAD` and check for outstanding port work. Otherwise, after
reviewing the delta, run `git merge --no-ff --no-commit -s ours "$meter_head"`.
Inspect the index and parents. Commit the merge and confirm `HEAD^2` equals
`meter_head`. This keeps Chris’s original commits available to the reference
extractor. Keep JUCE, CMake, binaries, and submodules out of the Rust tree.

For a **partial backport**, record the selected commits, tests, and remaining
delta. Leave the history merge, full-sync pin, and reference fixture alone.

Use the [Rust port workflow](https://github.com/morganlinton/BeautifulRust/blob/355776404b0a115df476401f86e3cbe2bc9cd15d/skills/rust-port/SKILL.md).
Characterize behavior first and compare identical inputs.

- Read both process overloads and their initial state. Map sample counting, crossing polarity, precision-specific constants, and follower order to [the analyzer](../../../meter/src/analyzer.rs). Cover both precisions, multiple rates, block splits, and startup.
- Trace messages through idle and paint. Compare [score](../../../meter/src/score.rs), [history](../../../meter/src/stream.rs), [plot geometry](../../../plot/src/lib.rs), and [the view](../../../editor/src/view.rs). Check transport inversion, hold, reset, resize, and reopening. Score once per completed window.
- Review intentional differences in [PORTING.md](../../../PORTING.md) before removing guards. Review changed C++ before running the extractor. Check source markers, sample sequence, message order, and fixture fields. Update [test inputs](../../../validation/stimulus.rs) and [comparison](../../../meter/tests/reference.rs) together. Preserve exact analyzer bits and the existing display tolerance.

Only after accounting for the full Meter range, update `REV` and the source
links in PORTING.md together. Diagnose mismatches before regenerating with
`python3 -B validation/reference.py`. Inspect the CSV diff and carry over
applicable license and documentation changes in the port commit.

## Update rsAirwindows crates

For a suite-only update, leave Meter history, `REV`, and
`validation/reference.csv` untouched. Change all rsAirwindows `rev` entries
in the workspace manifest together to the reviewed 40-character
`suite_head`. Keep the public Git URL.
Adapt rsMeter callers to changed APIs and features. Never merge the suite
or copy its crates into rsMeter.

Refresh the lockfile through Cargo and inspect the resolution. Avoid a
workspace-wide `cargo update`. The last command should print only `rs-meter`.

```sh
cargo tree --workspace --all-features --depth 0
python3 -B .agents/skills/airwindows-meter-sync/scripts/suite_pin.py --expect "$suite_head"
git diff -- Cargo.toml Cargo.lock
cargo tree --locked -p rs-meter --edges normal
```

Regenerate and review the [dependency notices](../../../PORTING.md#updating-dependency-notices).
Check [credits](../../../THIRD_PARTY.md). Keep the pin, lockfile, affected
callers, tests, and any notice changes together.

## Verify and finish

Run [contributor checks](../../../CONTRIBUTING.md#check-a-change) and test
the [affected hosts](../../../PORTING.md#load-the-native-formats). Preserve
transparent stereo pass-through, stable IDs, zero latency, and allocation-free
processing. Keep format-specific unsafe code outside the analyzer.

- Exercise the standalone app and embedded editors for GPUI changes. Check resize, reopen, and unload. Cover CLAP, VST3, Linux LV2, and [32-bit hosts](../../../CONTRIBUTING.md#32-bit-hosts) where affected.
- Check AUv2 and the [AUv3 host](../../../PORTING.md#exercise-the-mac-editor-and-auv3) separately. Check [Rack 2](../../../CONTRIBUTING.md#vcv-rack-2) for module or SDK packaging changes.
- Keep expected identities independent in the test host. Rehearse rsMeter’s [numbered build](../../../CONTRIBUTING.md#numbered-builds) with `cargo xtask release` on committed `HEAD`. Leave the workspace at `0.0.0` and INSTALL.txt at `rsMeter 0`.

For observable changes, update the README, installation instructions,
changelog, and [Meter guide](../../../docs/manual/) in this repository.
Follow the [guide and screenshot instructions](../../../CONTRIBUTING.md#edit-the-meter-guide).
The shared manual takes its content from a released rsMeter revision.
Report both applicable revision pairs, behavior changes, intentional
differences, tests, and anything unverified.

When publication is requested, use one PR. If it carries Meter ancestry,
use a **regular merge commit** after checks pass. Fetch merged main and
verify `git merge-base --is-ancestor "$meter_head" origin/main`. A suite-only
PR can use the normal squash workflow. CI creates the numbered tag and
immutable source release. Install only when requested, following
[INSTALL.txt](../../../INSTALL.txt). Replace only verified rsMeter bundles,
keep AUv3 inside the app, and leave other plug-ins untouched.
