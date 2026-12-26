# Porting Airwindows Meter

The reference is Chris Johnson’s [Meter 0.6.5 at `103a757`](https://github.com/airwindows/Meter/tree/103a75799695c387063ec824160b259453574854).
The rewrite started at [`e006fcd`](https://github.com/airwindows/Meter/tree/e006fcdf31dd1e871102eca171b399094a48d301).
The 0.2.0 sync preserves Chris’s next commit as a merge parent. Only the
reference comparison uses the original C++ from Git. The app and plug-ins
use the Rust implementation at build time and at run time.

## Where the behavior lives

| Original source | Rust implementation | Responsibility |
| --- | --- | --- |
| [PluginProcessor.cpp](https://github.com/airwindows/Meter/blob/103a75799695c387063ec824160b259453574854/source/PluginProcessor.cpp) | [analyzer.rs](meter/src/analyzer.rs) | Per-sample followers and both input precisions |
| [PluginProcessor.h](https://github.com/airwindows/Meter/blob/103a75799695c387063ec824160b259453574854/source/PluginProcessor.h) | [stream.rs](meter/src/stream.rs) | Transport, complete stereo measurements and delivery to the editor |
| [AirwindowsUI.cpp](https://github.com/airwindows/Meter/blob/103a75799695c387063ec824160b259453574854/source/AirwindowsUI.cpp) | [column.rs](meter/src/score/column.rs), [ribbon.rs](meter/src/score/ribbon.rs), [score.rs](meter/src/score.rs) and [plot](plot/src/lib.rs) | Dots, beams, clip streaks, color, balance and score |
| [PluginEditor.cpp](https://github.com/airwindows/Meter/blob/103a75799695c387063ec824160b259453574854/source/PluginEditor.cpp) | [view.rs](editor/src/view.rs), [sweep.rs](plot/src/sweep.rs), [session.rs](editor/src/session.rs) and [window.rs](editor/src/window.rs) | Controls, history, state and a native GPUI view |

The [standalone app](app/src/standalone.rs) owns its GPUI event loop. A plug-in
lets the host own its window and event loop. The pinned `airwindows-gpui`
crate handles native AppKit, Win32 and X11 windows, rendering, input and
visibility. All meter drawing lives here, including the scales and compact
display. The app and DAW plug-ins share the same `MeterView`. Rack uses
NanoVG and the same retained Rust sweep geometry on its display thread.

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

## Score since 0.2.0

[Chris’s scoring change](https://github.com/airwindows/Meter/commit/103a75799695c387063ec824160b259453574854)
leaves both audio callbacks untouched. The score still uses the separation
between the peak, slew and bass bars and the widths of the three beams.
A window now adds its full contribution, without a cap based on squared
volume. Both upstream duration counters start at 32 and advance by
`0.5 + 0.5 × smoothed volume`. This gives the end of a fade more influence.
Rust keeps one counter. The displayed score uses its previous value for
the rising fraction, and the marker color uses the updated value.

The new divisor measures how evenly the dark ribbon dots fill the strip.
Each of rows 1 through 19 starts with weight one. At each measurement,
add the existing dots through the cursor, then the replacement dot. Divide
the sum of the row weights by the largest row weight. Divide the scaled
score by that ratio before adding the remaining dots to the running
weights. The individual additions and division use `f32`, in the same
order as Meter’s paint loop. Grouping the additions by row changes the
result over a long run. On the first sweep, every dot ahead of the cursor
has zero weight, so the scorer skips that part of the scan until wrap.
Dot intensity sets both the offset and height
of the mark. The rising cursor pulse uses the new, smaller increment.

The scorer uses Meter’s default 1,280-column sweep regardless of editor
size. At the wrap, Meter increments its cursor to zero before it checks
for a preceding column. The bars and score hold for that one window while
the analyzer, ribbon history and marker animation continue. The GPUI
plot reflows separately. The same measurements give the same score in
a compact editor or a full-size window, even after a resize.

## Real-time behavior and intentional differences

The analyzer crate forbids unsafe code and has no runtime dependencies.
One writer publishes into 5,150 preallocated slots, about 220 seconds of
measurements. Each slot holds the original 18 floats in nine atomic
64-bit words, with left and right in the low and high halves respectively.
A reader checks the sequence before and after loading all nine words.
The audio thread never waits for a reader and never calls GPUI.
Editors can fall behind, close or reopen. After an overrun or reopen, each
editor rebuilds its score and sweep from the measurements still retained.

Hold freezes analysis, including the partial window. Reset clears completed
measurements and the transport override, leaving the current audio window
and followers intact. A host reset or sample-rate change also resets the
analyzer. With no usable transport the meter runs freely. CLAP and LV2
transport events can change that behavior in the middle of a block. AUv2 accepts
host callback records through either complete transport function pointer.
Each registration replaces the entire record and clears omitted callbacks.

- The measurement tap treats non-finite samples as zero, bounds extreme
  inputs to ±1,000,000 and clears vanishing filter state. Host samples
  remain unchanged. Initial state, silence, empty score denominators and
  out-of-range bin indices have defined behavior.
- A step down to silence can leave a nonzero slew in a window with no
  peak. Meter’s sine calculation then produces a NaN and its bin limiter
  selects the upper bound. The Rust scorer saturates that same bin and
  emits a zero-size marker so the plot receives finite coordinates.
- The right bass marker uses the right peak for both dimensions. In the
  original, the height also used the left peak. Each sweep column now
  carries the measurements and colors that produced it.
- The graphite GPUI layout replaces the JUCE controls, XML skins and
  global sizing preferences. The plug-in editor starts at 1,280 × 720.
  It accepts 160 × 80 through 5,150 × 2,880 and uses the compact display
  below 310 wide or 250 high. CLAP, VST3, LV2 and AUv2 use `RSM1` to store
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
| [LV2](lv2/src) | `https://github.com/robhanlon22/rsMeter#lv2` | Non-interleaved 32-bit float |
| [VCV Rack 2](rack/README.md) | Plug-in `rsMeter`, model `Meter` | 32-bit float volts, up to 16 channels per cable |

The identities follow the rsAirwindows namespace. The two Audio Units have
distinct subtypes so a host can list both. There are no parameters that
affect sound.

CLAP and VST3 support both precisions in 64-bit and 32-bit hosts. Linux
LV2 supports both host widths too. The [i686 builds](CONTRIBUTING.md#32-bit-hosts)
use a matching editor, window handles and validation process.

The [LV2 time port](lv2/src/timeline.rs) accepts optional
[`time:Position`](https://lv2plug.in/ns/ext/time) objects in a frame-timed
atom sequence. A speed of zero holds past frame zero, and reverse playback
runs the analyzer. Sparse updates retain earlier fields between events and
blocks. Disconnecting the port restores free running. The X11 UI shares
the session through instance access. An audio-only host can omit the UI
and URI map. The analyzer then runs freely. To save or restore the editor
dimensions, the host can supply its map at creation or during the state call.

Rack has no DAW playhead. Its manual hold and CV gate stop measurement.
The reset button and trigger clear the partial window as well as the
history and manual hold. The Rust analyzer sees only the selected pair at
the [Rack reference level](https://vcvrack.com/manual/VoltageStandards)
of ±5 V. The SDK module independently copies every input voice to its own
output at the original voltage, including during bypass.

AUv2 hosts can ask the component's `NSBundle` for the class named by
`kAudioUnitProperty_CocoaUI`. A class registered at runtime was visible
to a global lookup but absent from that bundle. The small [Objective-C
factory](au/src/factory.m) gives the class a home in the component
executable. The [build](au/build.rs) selects the SDK's opaque AudioUnit
type so Objective-C and Rust agree on the view method's parameter type.
The factory returns a new [Rust view](au/src/view.rs) for the requested
unit. All drawing and interaction stay in GPUI.

## Unsafe boundaries

The meter and GPUI editor crates forbid unsafe Rust. The standalone input
and event loop, production CLAP audio and editor code, and AUv2 preset
decoder do too. The native adapters borrow the host's buffers for one
callback. Only samples and slices reach the analyzer. No borrowed host
buffer enters the measurement history or reaches the editor.

The [workspace manifest](Cargo.toml) pins the shared code to a single
[rsAirwindows](https://github.com/robhanlon22/rsAirwindows) revision.
Review both sides of each host boundary when changing that pin.

| Boundary | Meter owns | Shared code to review |
| --- | --- | --- |
| [CLAP](clap/src) | [Stereo audio](clap/src/audio.rs), editor sizing, host track color and state | Native API selection and editor attachment in `airwindows-clap-core` |
| [AUv2](au/src) | [Property storage](au/src/properties.rs), [stereo loans and render cache](au/src/render.rs), transport and the [Cocoa view](au/src/view.rs) | Listener lifetimes, stream descriptions, source pulls, buffer headers and timestamps in `airwindows-au-core` |
| [AUv3](auv3/src) | Stereo negotiation, AppKit controller, [meter lifecycle](auv3/src/render.rs) and [transport block ownership](auv3/src/render/host.rs) | Extension entry point, buses, preset, render block and buffers in `airwindows-auv3-core`, planar float descriptions in `airwindows-au-core` |
| [VST3](vst3/src) | COM callbacks, host streams, editor sizing and [channel planes](vst3/src/audio/planes.rs) | Single-component factory, loader exports and native parent handles in `airwindows-vst3-core` |
| [LV2](lv2/src) | Stereo planes, transport offsets, state and [editor session](lv2/src/ui.rs) | Host feature lookup, URIDs and X11 lifecycle in `airwindows-lv2-core` |
| [Rack](rack/src) | [SDK module](rack/src/bridge.cpp), CV and separate Rust engine and display [handles](rack/src/abi.rs) | SDK packaging and archive validation in `airwindows-packaging` |
| [Linux startup](app/src/main.rs) | Select the X11 graphics driver before the standalone app starts threads | Native plug-in windows follow their host's event loop |

Review the contracts on unsafe declarations as well. In particular, the
AUv3 transport block can cross threads only because the host supplies it
for rendering. The engine takes an exclusive borrow before calling it.
The host must keep its pointers valid for the agreed sizes and lifetimes.
Null, alignment and length checks alone cannot establish that guarantee.
AUv2 finishes writing the pass-through output before calling the host
for transport. This releases the buffer headers first. The analyzer uses
the private copy of both input channels.

## Verification

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked --release --workspace --all-features
cargo doc --locked --workspace --no-deps
cargo xtask package
cargo xtask verify --gui
```

The [reference test](meter/tests/reference.rs) checks 322 recorded windows
from [the original](validation/reference.csv). It compares all 18 message
values bit for bit and 16 display values with tolerance
`0.00002 × max(1, abs(expected))`. The vectors exercise both input
precisions at 44.1, 48, 88.2, 96, 132.3, 176.4 and 192 kHz, including
silence, impulses, DC, clipping and different left and right signals. The
48 kHz run continues for 1,344 windows per precision, including a fade
into silence and the first ribbon wrap. Compared with 0.1.0, all 4,464
analyzer values at the original 248 checkpoints agree bit for bit.
Progress and score changed at 234 of those checkpoints.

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

The [native host](validation/src/main.rs) checks the packaged app's
`--version` output and loads the plug-ins from `dist/` to check their
identities, versions, state and audio. It defines the expected IDs
independently and links no rsMeter product code. It uses
`airwindows-host-kit` for native windows, module loading and Mac bundle
checks, including all five property lists and the AUv3 extension.
Omit `--gui` for a headless audio and state check.
On Windows the GUI check loads CLAP followed by VST3 four times in one
process. It confirms that each library is mapped while in use and unloaded
after its last instance closes.
On Linux use `xvfb-run -a -s "-noreset -screen 0 1280x800x24"` before the command
for a virtual X11 display. The X11 tests check visible pixels and updates
after processing as well as attachment, resize and reopening.
Both Linux CI hosts set `RSAIRWINDOWS_XVFB_DRAG=1` to click Hold, Reset,
the plot and Resume and verify the painted control state. Only enable this
inside a private Xvfb session. The check moves the pointer on that display.

The [LV2 probe](validation/src/lv2.rs) uses the public C ABI to load
the staged library. It checks split, in-place and crossed ports and live
transport changes. It exercises state with URI mapping at instantiation,
only during save and restore, and absent altogether. Use `--lv2-info` for
independent Lilv discovery. Repeat with `--i686` for the 32-bit Linux
plug-ins. Both 32-bit CI jobs also compare measurements and score with
the recorded C++ windows, including single and double precision.
The [Rack SDK host](validation/rack.cpp) exercises the packaged module,
polyphony, CV and bypass. The [panel check](validation/rack_display.cpp)
renders measured data to a NanoVG framebuffer and compares pixels in each
lane. It uses Apple's software OpenGL renderer on macOS and a hidden
GLFW window on Linux. See the
[Rack prerequisites](CONTRIBUTING.md#vcv-rack-2).

On macOS, AUv2 registration is local to the validation process. Even the
headless check resolves the advertised factory through `NSBundle.classNamed`.
The GUI check creates two views from that class and verifies the Metal
surface before and after resize. Run these extra tests in a graphical
session for the editor and AUv3 controller.

```sh
cargo run --locked -p rs-meter-editor --example host
cargo run --locked -p rs-meter-auv3 --example auv3_host
```

The [AppKit host](editor/examples/host.rs) drives clicks, hold, resume,
reset, hide, resize and reopen. Pass an existing directory after `--`
to capture just its test window. The [AUv3 host](auv3/examples/auv3_host.rs)
uses the controller and AudioToolbox render block in process. It checks
the stereo declaration, default preset, buffer ownership, crossed input
planes, resource reallocation, bypass and the seven rates. The shared
AppKit test window opens the editor before unit creation, resizes it and
checks for leftover views after closing and reopening. Append
`-- --headless` to skip the window. These tests require neither a DAW nor
a physical input.

For independent checks of a fresh Mac package, run
[clap-validator](https://github.com/free-audio/clap-validator) and
[pluginval](https://github.com/Tracktion/pluginval) directly on the bundles.

```sh
clap-validator validate "$PWD/dist/rsMeter.clap"
pluginval --strictness-level 10 --validate "$PWD/dist/rsMeter.vst3"
```

clap-validator 0.4.1 skips checks for optional features that rsMeter
doesn't expose, including parameters, note ports, preset discovery and
configurable audio ports. The native host checks the fixed stereo layout.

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
