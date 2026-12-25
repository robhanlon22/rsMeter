# Porting Airwindows Meter

The reference is Chris Johnson’s [Meter 0.6.5 at `e006fcd`](https://github.com/airwindows/Meter/tree/e006fcdf31dd1e871102eca171b399094a48d301).
That revision is also the parent of the rewrite in this repository. The
application and plug-ins use Rust at build time and at run time. Only the
reference comparison uses the original C++ from that Git revision.

## Where the behavior lives

| Original source | Rust implementation | Responsibility |
| --- | --- | --- |
| [PluginProcessor.cpp](https://github.com/airwindows/Meter/blob/e006fcdf31dd1e871102eca171b399094a48d301/source/PluginProcessor.cpp) | [analyzer.rs](meter/src/analyzer.rs) | Per-sample followers and both input precisions |
| [PluginProcessor.h](https://github.com/airwindows/Meter/blob/e006fcdf31dd1e871102eca171b399094a48d301/source/PluginProcessor.h) | [stream.rs](meter/src/stream.rs) | Transport, complete stereo measurements and delivery to the editor |
| [AirwindowsUI.cpp](https://github.com/airwindows/Meter/blob/e006fcdf31dd1e871102eca171b399094a48d301/source/AirwindowsUI.cpp) | [score.rs](meter/src/score.rs) and [plot.rs](editor/src/plot.rs) | Dots, beams, clip streaks, color, balance and score |
| [PluginEditor.cpp](https://github.com/airwindows/Meter/blob/e006fcdf31dd1e871102eca171b399094a48d301/source/PluginEditor.cpp) | [view.rs](editor/src/view.rs), [session.rs](editor/src/session.rs) and [window.rs](editor/src/window.rs) | Controls, history, state and a native GPUI view |

The [standalone app](app/src/main.rs) owns its GPUI event loop. A plug-in
lets the host own its window and event loop. The pinned `airwindows-gpui`
crate handles native AppKit, Win32 and X11 windows, rendering, input and
visibility. All meter drawing lives here, including the scales and compact
display. The app and plug-ins share the same `MeterView`.

## Measurements and timing

- The window closes on the first sample **past** `1881 / 44100 × sample_rate`.
  That gives 1,882 samples at 44.1 kHz and 2,048 at 48 kHz. The window crosses
  host buffer boundaries. The timing reference comes from Meter itself.
- Slew is `abs(sample - previous) / 32000 × sample_rate`. Sign-change
  intervals advance by `44100 / sample_rate` per sample. Exact zeros extend
  the current interval. The peak message contains the square root of the
  maximum absolute sample. The original “RMS” follower tracks rectified
  level. Replacing it with a mean square would move the beam.
- Both paths calculate in double precision and publish nine `f32` values
  per channel. In the single-precision callback the slew coefficient is
  `1 / sample_rate`. The double callback uses `1.618 / sample_rate` and
  promotes the single-precision literal `161.8f` for the deviation weight.
  Both retain the original single-precision `0.382f` peak hold factor.
- The scorer keeps the 14-bin weighting and reflection, shared left-to-right
  clipping state, previous-frame color, and order of the cumulative score
  update. It advances once per complete measurement. A resize or extra
  repaint cannot change the score.

## Real-time behavior and intentional differences

The analyzer crate forbids unsafe code and has no runtime dependencies.
One writer publishes into 5,150 preallocated slots, about 220 seconds of
measurements. A reader checks the sequence around each set of 18 atomic
values. The audio thread never waits for a reader and never calls GPUI.
Editors can fall behind, close or reopen. After an overrun or reopen, each
editor rebuilds its score and sweep from the measurements still retained.

Hold freezes analysis, including the partial window. Reset clears completed
measurements and the transport override, leaving the current audio window
and followers intact. A host reset or sample-rate change also resets the
analyzer. With no usable transport the meter runs freely. CLAP transport
events can change that behavior in the middle of a block.

- The measurement tap treats non-finite samples as zero, bounds extreme
  inputs to ±1,000,000 and clears vanishing filter state. Host samples
  remain unchanged. Initial state, silence, empty score denominators and
  out-of-range bin indices have defined behavior.
- The right bass marker uses the right peak for both dimensions. In the
  original, the height also used the left peak. Each sweep column now
  carries the measurements and colors that produced it.
- The graphite GPUI layout replaces the JUCE controls, XML skins and
  global sizing preferences. The plug-in editor starts at 1,280 × 720.
  It accepts 160 × 80 through 5,150 × 2,880 and uses the compact display
  below 310 wide or 250 high. CLAP, VST3 and AUv2 use `RSM1` to store
  only the size. AUv3 uses the view controller’s preferred size.
  Original Meter presets and session IDs are separate.
- The app reads WAV data in real time on a cancellable worker, padding
  the last partial window with zeros. Live input uses CPAL. On X11 with
  default driver selection, the standalone process excludes Mesa lavapipe
  to avoid a black software Vulkan surface. The plug-in bridge handles its
  own fallback locally and leaves the host environment alone.

## Native formats

| Target | Identity | Stereo samples |
| --- | --- | --- |
| [CLAP](clap/src) | `rsAirwindows.Meter` | 32- or 64-bit float |
| [VST3](vst3/src) | Processor UID words `72734157 70726f63 a5aeaad8 38fe962c` | 32- or 64-bit float |
| [AUv2](au/src) | `aufx EOMK rsAw` | 32- or 64-bit float |
| [AUv3](auv3/src) | `aufx EOM3 rsAw` | Non-interleaved 32-bit float |

The identities follow the rsAirwindows namespace. The two Audio Units have
distinct subtypes so a host can list both. There are no parameters that
affect sound.

## Verification

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --release --workspace --all-features
cargo doc --locked --workspace --no-deps
cargo xtask package
cargo run --locked -p rs-meter-validation -- --gui
```

The [reference test](meter/tests/reference.rs) checks 248 recorded windows
from [the original](validation/reference.csv). It compares all 18 message
values bit for bit and 12 display values with tolerance
`0.00002 × max(1, abs(expected))`. The vectors exercise both input
precisions at 44.1, 48, 88.2, 96, 132.3, 176.4 and 192 kHz, including
silence, impulses, DC, clipping and different left and right signals. The
48 kHz run continues for 384 windows to check the accumulated score.

To audit the fixture with Python 3, a C++20 compiler and the reference
commit available in Git, run `python3 validation/reference.py --check`.
The [script](validation/reference.py) extracts the original process loops,
message handling, idle and paint calculations, stubs out drawing and runs
one idle and paint per measured window. The `--check` option compares the
CSV byte for byte. Omit it to regenerate the fixture after a source update.

On Linux and macOS, `cargo xtask test` writes a fresh comparison to
`target/meter-upstream.csv` and runs the Rust assertions against both
that file and the checked-in CSV. This allows for small platform differences
in display rounding while requiring identical analyzer bits. The Windows
task and a direct `cargo test` use the checked-in fixture alone.

The [native host](validation/src/main.rs) loads this checkout’s release
artifacts from `dist/`. Omit `--gui` for a headless audio and state check.
On Linux use `xvfb-run -a -s "-screen 0 1280x800x24"` before the command
for a virtual X11 display. The X11 tests check visible pixels and updates
after processing as well as attachment, resize and reopening.

On macOS, AUv2 registration is local to the validation process. Run these
extra tests in a graphical session for the editor and AUv3 controller.

```sh
cargo run --locked -p rs-meter-editor --example host
cargo run --locked -p rs-meter-auv3 --example auv3_host
```

The [AppKit host](editor/examples/host.rs) drives clicks, hold, resume,
reset, hide, resize and reopen. Pass an existing directory after `--`
to capture just its test window. The [AUv3 host](auv3/examples/auv3_host.rs)
uses the controller and AudioToolbox render block in process. It checks
the stereo declaration, default preset, buffer ownership, resource
reallocation, bypass and the seven rates. Append `-- --headless` to
skip the window. These tests require neither a DAW nor a physical input.

For a separate out-of-process check, launch the packaged Mac app and use
`pluginkit -m -i com.github.robhanlon22.rsMeter.app.auv3 -v` to check that
macOS discovered the intended build. Then run
`auval -v aufx EOM3 rsAw -oop -strict -r 2 -stress 30`. Verify that it
reports the explicit channel pair `[2, 2]` and passes both iterations.

## Updating dependency notices

After changing dependencies, use cargo-about 0.9.3 and inspect the generated
notices. The separate [credits](THIRD_PARTY.md) cover adapted sources and
the private workspace crates excluded by [the configuration](xtask/notices/about.toml).

```sh
cargo about generate --locked --workspace --config xtask/notices/about.toml \
    xtask/notices/licenses.hbs -o target/DEPENDENCIES.txt
python3 - <<'PY'
from pathlib import Path
text = Path("target/DEPENDENCIES.txt").read_text()
Path("DEPENDENCIES.txt").write_text("\n".join(line.rstrip() for line in text.splitlines()).rstrip() + "\n")
PY
```
