---
name: airwindows-meter-sync
description: Audit or port changes from Chris Johnson’s airwindows/Meter to rsMeter. Use for full upstream syncs, selected backports and comparisons of Meter revisions.
---

# Sync Airwindows Meter

Use the [Rust port workflow](https://github.com/morganlinton/BeautifulRust/blob/355776404b0a115df476401f86e3cbe2bc9cd15d/skills/rust-port/SKILL.md). Characterize observable behavior first, then port it and compare identical inputs. Run commands from the rsMeter root. The upstream is [airwindows/Meter](https://github.com/airwindows/Meter). The pinned rsAirwindows crates supply native window and plug-in infrastructure, validation helpers, packaging and release tooling. The analyzer and score live in rsMeter.

## Inventory

Use the user’s range when given. Otherwise read the last full source revision from `REV` in [validation/reference.py](../../../validation/reference.py) and cross-check the links in [PORTING.md](../../../PORTING.md). Compare **two upstream revisions**. Diffing against the rewritten Rust tree would show the entire port.

For a latest-upstream request, capture the candidate before another fetch changes `FETCH_HEAD`. The helper also works offline with local commits.

```sh
base=$(sed -n 's/^REV = "\([a-f0-9]*\)"$/\1/p' validation/reference.py)
git fetch --no-tags https://github.com/airwindows/Meter.git HEAD &&
candidate=$(git rev-parse --verify 'FETCH_HEAD^{commit}')
python3 -B .agents/skills/airwindows-meter-sync/scripts/upstream_delta.py "$base" "$candidate"
git log --oneline "$base..$candidate"
git diff --no-renames "$base" "$candidate" -- source tests VERSION CMakeLists.txt
```

Inspect all paths in the inventory, including renames, additions, packaging, headers and documentation. A project version change alone says little about measurement behavior. Check for divergent history or a baseline missing from the fork’s ancestry. For a read-only audit report the two SHAs, changes, affected Rust code and suggested coverage, then stop. If there is no delta, check for outstanding port work and skip release work.

## Preserve history for full syncs

Start a clean, dedicated branch from the fork’s latest `origin/main`. Recheck the baseline. Confirm the candidate descends from it. Review the source delta before merging. If the candidate is already an ancestor of the branch, skip a duplicate merge and identify any remaining port work.

For a full sync, preserve Chris’s commits with `git merge --no-ff --no-commit -s ours "$candidate"` on the clean branch. This records the original ancestry while retaining the Rust tree. Inspect the index and parents, then commit the merge. Check that `HEAD^2` is the captured candidate. Carry over applicable license and documentation updates in the follow-up commit. Keep JUCE, CMake, original binaries and submodules out of the product.

For a **partial backport**, inspect only the requested changes, record the source SHAs and any remaining delta, and leave the full-sync pin and history merge alone. A selected change can require its own test vector or correction. Keep the full reference reproducible.

## Map and test each difference

- Read both process overloads and their initial state. Map sample counting, crossing polarity, precision-specific constants and follower order to [the analyzer](../../../meter/src/analyzer.rs). Cover both precisions, multiple rates, block splits and startup. Preserve transparent stereo pass-through, stable host IDs, zero latency and allocation-free processing.
- Trace processor messages through the idle callback and paint calculations. Compare [score.rs](../../../meter/src/score.rs), [stream.rs](../../../meter/src/stream.rs), [the plot](../../../editor/src/plot.rs) and [the GPUI view](../../../editor/src/view.rs). Cover transport inversion, hold, reset, resize and reopening where relevant. Score once per completed window.
- For upstream fixes, review the intentional differences in [PORTING.md](../../../PORTING.md) before removing any guard. For host changes check CLAP, VST3, AUv2, AUv3 and the standalone app separately. Keep format-specific unsafe code outside the analyzer.
- Review changed C++ before running the reference extractor. Check its source markers, generated sample sequence, message order and fixture fields. Update the Rust [test inputs](../../../validation/stimulus.rs) and [comparison](../../../meter/tests/reference.rs) together. Preserve exact analyzer message bits and the existing display tolerance. Diagnose unexpected mismatches before updating the fixture.

## Verify and finish

Once the entire upstream range is accounted for, update `REV` and the source links in PORTING.md together. Regenerate with `python3 -B validation/reference.py` and inspect the CSV diff. Update the README, install instructions and changelog for observable changes and coordinate any changes to the [unified guide](https://robhanlon22.github.io/rsAirwindows/meter/) in rsAirwindows. Keep the Rust changes, pin and documentation together after the ancestry merge. Leave the workspace at `0.0.0` and INSTALL.txt at `rsMeter 0`. Rehearse the committed [numbered build](../../../CONTRIBUTING.md#numbered-builds) with `cargo xtask release`.

Use [the contributor checks](../../../CONTRIBUTING.md) for lint, tests, package verification and CI. The Linux comparison runs the original source and the checked-in fixture through the same Rust assertions. Report exact revisions, changed behavior, intentional differences and anything unverified.

When publishing a full sync is requested, use one PR and a **regular merge commit** after the required checks pass. A squash would discard the upstream parent needed by future checkouts. Verify `git merge-base --is-ancestor "$candidate" origin/main` after fetching the merged branch. CI creates the numbered tag and immutable source release after the main checks pass. Installation is a separate action. When installation is requested, replace only the verified rsMeter bundles in [INSTALL.txt](../../../INSTALL.txt), keep the AUv3 inside the app and leave Chris’s Meter and other plug-ins untouched.
