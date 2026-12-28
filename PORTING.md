# Porting Airwindows Meter

rsMeter measures the audio as it arrives. At 48 kHz, it produces
one stereo measurement every 2,048 sample pairs, even when the host sends
blocks of 32, 512, and 127 samples in succession. Redrawing the window
doesn’t advance the measurement. Hiding, resizing, or closing the editor
leaves the analyzer running.

The reference is Chris Johnson’s
[Meter 0.6.8 at `abb9b21`](https://github.com/airwindows/Meter/tree/abb9b21bc19a64fbe10612266fec32a0e0507684).
The port started at [`e006fcd`](https://github.com/airwindows/Meter/tree/e006fcdf31dd1e871102eca171b399094a48d301).
Full syncs retain Chris’s commits as merge parents. The
[reference comparison](#compare-measurements-with-the-original) extracts
C++ from Git. Building and running rsMeter requires no JUCE checkout or
original Meter binary.

[Measurements](#measurements-and-timing) · [Score](#score-since-020) ·
[History and replay](#history-and-replay) · [Native formats](#native-formats) ·
[Unsafe boundaries](#unsafe-boundaries) · [Verification](#verification)

## Where the behavior lives

```text
Stereo in ──────────────────────────────────► Stereo out
    │
    └─► Analyzer ─► Meter history ─► Reader ─► Scorer ─► Sweep
        audio callback               one cursor per view
```

The host adapter owns pass-through. The analyzer sees a copy or a borrowed
slice of samples. The history stores measurements, so a view can replay
them without keeping audio buffers alive.

| Original | In this port |
| --- | --- |
| [PluginProcessor.cpp](https://github.com/airwindows/Meter/blob/abb9b21bc19a64fbe10612266fec32a0e0507684/source/PluginProcessor.cpp) | [Analyzer](meter/src/analyzer.rs) follows both channels in the negotiated precision. |
| [PluginProcessor.h](https://github.com/airwindows/Meter/blob/abb9b21bc19a64fbe10612266fec32a0e0507684/source/PluginProcessor.h) | [Meter, Monitor, and Reader](meter/src/stream.rs) handle transport, publication, and replay. |
| [AirwindowsUI.cpp](https://github.com/airwindows/Meter/blob/abb9b21bc19a64fbe10612266fec32a0e0507684/source/AirwindowsUI.cpp) | [Columns](meter/src/score/column.rs), [ribbon](meter/src/score/ribbon.rs), and [scorer](meter/src/score.rs) produce the [plot geometry](plot/src/lib.rs). |
| [PluginEditor.cpp](https://github.com/airwindows/Meter/blob/abb9b21bc19a64fbe10612266fec32a0e0507684/source/PluginEditor.cpp) | The [GPUI view](editor/src/view.rs) owns a [sweep](plot/src/sweep.rs). The [session](editor/src/session.rs) survives the [native window](editor/src/window.rs). |

The [standalone app](app/src/standalone.rs) owns its event loop. A DAW
owns the parent window and event loop for an embedded editor.
`airwindows-gpui` supplies the AppKit, Win32, or X11 child, rendering,
input, and visibility. Both paths use `MeterView`. Rack draws the same
Rust sweep with NanoVG on its display thread.

## Measurements and timing

An **observation window** ends on the first sample pair *past*
`(1881 / 44100) × sample_rate`. The strict comparison matters at 44.1 kHz,
where the threshold is exactly 1,881 and the window contains **1,882**
pairs. Host block boundaries have no effect. Both channels finish together,
producing a [frame](https://robhanlon22.github.io/rsMeter/api/rs_meter/type.Frame.html)
of nine `f32` values per side.

| Lane | Reading for one channel | Consequence |
| --- | --- | --- |
| Zero cross | Longest interval without a sign change, counting `44100 / sample_rate` per pair | Exact zeros extend the interval. The counter restarts at each window. |
| Peak | Square root of the largest absolute sample | An input peak of 0.25 produces `Reading::peak` of 0.5. |
| Slew | Maximum of `abs(sample − previous) / 32000 × sample_rate` | The previous sample survives a window boundary, so a step into silence still registers. |

The other six values describe three slow followers and their deviations.
Meter’s “RMS” follower smooths the absolute sample. Squaring the samples
would change the level line. The peak hold uses the previous window’s
linear maximum times the single-precision literal `0.382f`.

Both input paths calculate in `f64`. They use different coefficients
before rounding the message to `f32`.

| Input | Slew follower | Deviation weight |
| --- | --- | --- |
| Single precision | `1 / rate` | `161.8 / rate` |
| Double precision | `1.618 / rate` | `f64::from(161.8_f32) / rate` |

Use the source rate in hertz. The [Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/)
accepts finite rates from 1,000 through 1,536,000 Hz, including fractional
values. Only the rate shown in the editor is rounded to whole hertz.
Individual devices and hosts determine which rates they offer.

## Score since 0.2.0

A display advances its `Scorer` exactly once per frame. Each channel
contributes a dot to each lane. The scorer reflects outlying positions
into 14 bins, decays the weights, and computes the three bars. The
clipping streak uses one shared value updated left to right. The ribbon
color uses the previous bar history.

[Chris’s scoring change](https://github.com/airwindows/Meter/commit/103a75799695c387063ec824160b259453574854)
kept both audio callbacks intact. It gives quiet parts of a fade more
influence and rewards a wider spread of dots across the ribbon.

1. The widths of the three trend lines determine how much a window can
   contribute. A greater difference between the bars reduces that amount.
   The old cap based on squared volume is gone. Meter 0.6.8 also removes
   the cap on the cumulative contribution relative to duration.
2. Both original duration counters start at 32 and advance by
   `0.5 + 0.5 × smoothed volume`. Rust stores one counter. Meter 0.6.8
   follows decreases in the contribution/duration ratio immediately but
   limits increases per window to `0.00618033988749894 × volume²`.
   Equal or increasing limited values count as rising windows. Both the
   score and marker color use the updated fraction of rising windows and
   the unrestricted contribution/duration ratio. The marker radius uses
   that unrestricted ratio as well.
3. Each ribbon row from 1 through 19 starts with weight one. Add the old
   dots up to and including the cursor, then the new dot. Divide the sum
   of row weights by the heaviest row. A more even spread increases this
   divisor and lowers the score, all else equal.
4. Divide the scaled score by that ratio *before* adding the rest of the
   sweep to the running row weights. Preserve the individual `f32` additions
   in paint order. Grouping them by row changes long runs. On the first
   pass, dots ahead of the cursor have zero weight and can be skipped.

One detail is easy to lose in a port. The original increments the cursor
before looking for the preceding column. At wrap, the bars and score
hold for one window. The analyzer, ribbon history, and marker animation
continue. The port keeps this 1,280-column scoring cycle at every editor
size. Resizing changes the visible history only.

Dot intensity sets both the offset and the height of the ribbon mark.
The rising cursor pulse uses `(64 + animation) × 0.618`. The display
shows the integer part of scores below 1,000. Meter 0.6.8 floors finite
scores at 1.45 (displayed as 1) to keep the marker below the top ribbon.
An undefined or larger score appears as a dash. The separate moving score
marker appears at 40 or below.

### Ribbon cursor

Meter 0.6.7 draws a small histogram at the leading edge of the ribbon.
[`Scorer::ribbon_cursor`](meter/src/score.rs) reads the same row weights
that already determine the score. The cursor width is the square of the
score divisor, capped at 2.39 times the ribbon height. Rows 1 through 19
use black stripes with opacity `sin(row weight / heaviest weight)`.

Timing matters after the first sweep. The stripes use each row’s weight
after counting the tail, but the denominator and width come from the
earlier scoring step. At wrap, those two values hold while the rows keep
accumulating. Resizing changes the width cap without scoring again.
After reset the untouched part of the ribbon is white.

## Real-time behavior and intentional differences

### History and replay

Construct `Meter` before playback. Its single writer publishes complete
stereo frames to 5,150 preallocated slots, about 220 seconds at common
audio rates. Each slot stores the original 18 floats in nine atomic 64-bit
words, left in the low half and right in the high half. The writer marks
a slot invalid, writes the nine words, then publishes its sequence number.
The reader checks that number before and after reading. A slow view can
miss data, but it cannot mix channels from two frames or stall the writer.

A new `Reader` starts from the oldest retained frame. If the writer laps
a reader, the reader signals a gap with `None`. `Sweep` then resets its
scorer and replays the available frames. A regularly updated view can
accumulate a score for longer than 220 seconds. Reopening it after a
long pass can produce a different score because the oldest frames have
expired. Keep the editor open for the whole comparison.

### Hold, reset, and transport

Without usable host time, measurement runs freely. A stopped playhead
past the start freezes analysis, including the partial window. A click
inverts this rule. A second click restores it. The adapter keeps passing
audio in either state.

| Action | What happens to the measurement |
| --- | --- |
| Hold and resume | Preserve the partial window and followers. Skip live samples while held. |
| Desktop **Reset** or double-click | Clear completed frames and the score, then follow transport. Keep the partial window and filters. |
| Host calls `Meter::reset` | Clear history, partial window, and filter memory. Keep the current precision and manual override. |
| `Meter::prepare` succeeds | Start a new analyzer at the requested rate and precision and clear retained history. |
| Rack **RESET** or **TRIG** | Clear history, analyzer, and manual hold. A high **GATE** still holds. |

The [WAV reader](app/src/input.rs) supplies a lazy iterator. Hold stops
consuming it, so a file resumes at the same sample. A cancellable worker
paces reads at the file rate and zero-pads only the final partial window.
Live input uses CPAL. Both sources feed the first two channels to the
analyzer and mirror a single channel.

### Signal and display limits

- The measurement path maps non-finite input to zero, clamps finite
  samples to ±1,000,000, and clears follower state below `1e-200` in
  magnitude. The host receives the original samples.
- A sudden stop can produce nonzero slew and zero peak. The original sine
  calculation then yields a NaN and its bin limiter selects the upper
  bound. Rust saturates the same bin and sets the slew dot size to zero.
  Geometry stays finite. Initial state, empty score denominators, and
  out-of-range bins also have explicit handling.
- The original right bass marker used the left peak in its height.
  The Rust plot uses the right peak for both dimensions. Each column
  retains its own geometry and colors. A peak above 197 plot units
  starts a red streak at the bottom of the Peak lane. The peak dots
  and rectified level line appear only above one plot unit. Slew dots
  keep their measured height, even above the 200-unit lane boundary.
  These drawing rules leave the score and measurements unchanged.
- [`Paper`](plot/src/lib.rs) maps dot colors to distinguishable blues,
  greens and reds for each appearance. Visible dots span at least 1.5
  logical units around their original centers. The sweep retains the
  source values and the ribbon uses the measured colors. A theme change
  redraws the existing columns, including during Hold.
- The editor starts at 1,280 × 720 host units and accepts 160 × 80
  through 5,150 × 2,880. Below 310 wide or 250 high, the score and
  buttons replace the scale. The remaining width sets the visible
  history span. Resizing leaves the accumulated score intact.

### Saved state

CLAP, VST3, and LV2 save the editor size in a 12-byte
[session record](editor/src/session.rs). The first four bytes are `RSM1`.
The remaining eight encode a little-endian `u64` with width in the high
32 bits and height in the low 32. Restoring an invalid record leaves the
size unchanged. No plug-in saves the measurement history.

AUv2 appends a bypass byte to the size record and stores it in the
[`ClassInfo` dictionary](au/src/state.rs) alongside the component
identity and preset name. AUv3 uses the view controller’s preferred size.

## Native formats

The adapters expose no sound-changing parameters. The table describes
**sample precision**. Host bitness is a separate choice. Both
[32-bit and 64-bit hosts](CONTRIBUTING.md#32-bit-hosts) can use the
single- and double-precision paths in CLAP and VST3.

| Format | Host identity | Samples |
| --- | --- | --- |
| [CLAP](clap/src) | `rsAirwindows.Meter` | `f32` or `f64` |
| [VST3](vst3/src) | Processor UID words `72734157 70726f63 a5aeaad8 38fe962c` | `f32` or `f64` |
| [AUv2](au/src) | `aufx EOMK rsAw` | Planar `f32` or `f64` |
| [AUv3](auv3/src) | `aufx EOM3 rsAw` | Planar `f32` |
| [LV2](lv2/src) | `https://github.com/robhanlon22/rsMeter#lv2` | Planar `f32` |
| [VCV Rack 2](rack/README.md) | Plug-in `rsMeter`, model `Meter` | `f32` volts, up to 16 channels per cable |

### Host clocks and editors

**CLAP** can switch precision at a process call without discarding the
partial window. It and LV2 split analysis at transport event offsets
inside the block. VST3 reads the process context once per block.

**Audio Units** have distinct subtypes so a host can list both. AUv2
accepts complete host callback records ending at either transport
function pointer. Each registration replaces the previous record and
clears omitted callbacks. AUv3 retains its host transport block for the
lifetime of the render resources.

For AUv2, the host may ask the component’s `NSBundle` for the class in
`kAudioUnitProperty_CocoaUI`. A class registered only at runtime can be
visible globally yet absent from the bundle. The [Objective-C factory](au/src/factory.m)
puts the class in the component executable. The [build script](au/build.rs)
selects the SDK’s opaque AudioUnit type so both languages agree on the
method signature. The factory creates a [Rust view](au/src/view.rs)
for the requested unit. On first opening it fits the host’s size hint
or the default size to the screen’s visible area in points. Measuring a
view before attaching it leaves the session size alone.

**LV2** exposes left and right inputs on ports 0 and 1, outputs on 2 and
3, and an optional [time port](lv2/src/timeline.rs) on 4. It accepts
[`time:Position`](https://lv2plug.in/ns/ext/time) objects in a frame-timed
atom sequence. Speed zero holds past frame zero. Reverse playback runs.
Sparse events retain earlier fields across blocks. An empty connected
sequence keeps the clock. Disconnecting restores free running.

The LV2 audio path can run without a URI map. The host can supply the map
at instantiation or during state save and restore. The X11 UI requires
a parent, the idle interface, and access to the plug-in instance. It
shares the editor session with the audio plug-in.

**Rack** measures only the selected pair at the [±5 V reference level](https://vcvrack.com/manual/VoltageStandards).
The C++ bridge copies every voice independently at its original voltage.
A channel selection or input channel count change discards the old trace.
The [patch guide](rack/README.md) covers mono inputs, absent voices, and
the independent manual and gate holds.

On **Linux**, the standalone app excludes Mesa lavapipe at startup under
default X11 driver selection to avoid a black software Vulkan surface.
The plug-in renderer handles its fallback locally without changing the
host environment. On **Windows**, embedded editors try Vulkan and then
Direct3D 12 so a WGL window callback cannot outlive an unloaded DLL.

## Unsafe boundaries

The analyzer, plot, and GPUI editor crates forbid unsafe Rust. So do the
standalone input and event loop, production CLAP audio and editor code,
and AUv2 preset decoder. The adapters borrow buffers for one callback.
A host must keep its memory valid for the promised sizes and lifetimes.
Null, alignment, and length checks cannot establish that guarantee.

[Cargo.toml](Cargo.toml) pins the shared crates to one
[rsAirwindows](https://github.com/robhanlon22/rsAirwindows) revision.
Review both sides of the boundary when changing that pin.

| Boundary | rsMeter owns | Shared implementation |
| --- | --- | --- |
| [CLAP](clap/src) | [Stereo transfer](clap/src/audio.rs), track color, sizing, and state | `airwindows-clap-core` selects the native API and attaches the editor. |
| [VST3](vst3/src) | COM callbacks, streams, sizing, and [channel planes](vst3/src/audio/planes.rs) | `airwindows-vst3-core` supplies the factory, loader exports, and parent handles. |
| [AUv2](au/src) | [Properties](au/src/properties.rs), [buffer loans and render cache](au/src/render.rs), transport, and Cocoa view | `airwindows-au-core` handles listeners, formats, pulls, headers, and timestamps. |
| [AUv3](auv3/src) | Stereo negotiation, controller, [render lifecycle](auv3/src/render.rs), and [transport](auv3/src/render/host.rs) | `airwindows-auv3-core` supplies startup, buses, preset, render block, and buffers. `airwindows-au-core` describes planar samples. |
| [LV2](lv2/src) | Planes, transport, state, and [editor session](lv2/src/ui.rs) | `airwindows-lv2-core` handles features, URI mapping, and X11 lifecycle. |
| [Rack](rack/src) | [SDK bridge](rack/src/bridge.cpp), control voltages, and separate [engine and display handles](rack/src/abi.rs) | `airwindows-packaging` builds and verifies the SDK archive. |
| [Linux startup](app/src/main.rs) | Set driver selection before starting standalone threads | `airwindows-gpui` manages embedded windows in the host event loop. |

AUv2 accepts a render callback or upstream connection on input or global
scope for bus zero. Hosts can request unit-owned output with empty plane
headers. AUv2 copies both inputs before writing either output. It releases the
output headers before asking the host for transport and measures its own
copy. Repeated renders at a cached timestamp reuse the output and silence
flag without advancing the analyzer twice. The AUv3 transport block can
cross threads because the host supplies it for rendering. The engine takes
an exclusive, non-blocking borrow before calling it.

## Verification

Use the [contributor checks](CONTRIBUTING.md#check-a-change) for setup,
focused tests, lint, and packaging. For an optimized workspace run, use
`cargo test --locked --release --workspace --all-features`.

### Compare measurements with the original

The [reference test](meter/tests/reference.rs) checks 322 rows in
[reference.csv](validation/reference.csv). Each row records one completed
window, selected from a longer run. The [stimulus](validation/stimulus.rs)
includes silence, impulses, DC, clipping, and asymmetric stereo channels.

| Check | Required result |
| --- | --- |
| Window boundary | Exactly one frame at the expected sample count |
| 18 analyzer values | Identical `f32` bits for both channels |
| 38 display values, including the raw and rise-limited ratios, marker factor, cursor spread and 19 stripe opacities | Equality or absolute error at most `0.00002 × max(1, abs(expected))` for finite values |

Each precision runs at 44.1, 48, 88.2, 96, 132.3, 176.4, and 192 kHz.
At 48 kHz the test processes 1,344 windows through a fade into silence
and the first ribbon wrap. At the original 248 checkpoints, all 4,464
analyzer values match 0.1.0 bit for bit. Progress and score changed at
234 of those checkpoints in the 0.2.0 sync. The Meter 0.6.7 sync added
20 cursor fields. All 322 rows retained their previous measurements
and 16 display values. The Meter 0.6.8 sync changes scoring and rising
indication without changing the analyzer. The fixture separately checks
the unrestricted progress, rise-limited progress and marker factor.

On macOS and Linux, `cargo xtask test` runs the Rust assertions against
both the checked-in CSV and a fresh `target/meter-upstream.csv`. Windows
and direct Cargo tests use the recorded fixture by default. Set
`RSMETER_REFERENCE` to an absolute CSV path to test a second file.

For an exact fixture audit in a full clone, run the following command.

```sh
python3 -B validation/reference.py --check
```

The [extractor](validation/reference.py) compiles the original processing,
message, idle, and paint calculations with drawing calls stubbed out.
It runs one idle and paint per window. The byte comparison is stricter
than the display tolerance because math libraries can round differently.
Inspect differences before regenerating the fixture. Running the script
without `--check` or `--output` overwrites the checked-in CSV.

### Load the native formats

The [test host](validation/src/main.rs) defines expected identities
independently and links no rsMeter product code. It uses
`airwindows-host-kit` for module loading, windows, and Mac bundle checks.
Run [package and verify](CONTRIBUTING.md#test-the-packaged-plug-ins)
before testing in a DAW.

- **Windows** — With `--gui`, the host loads CLAP then VST3 four times
  in one process. It confirms each DLL is mapped during use and unloaded
  after the last instance closes.
- **Linux** — X11 tests check attachment, resize, reopen, visible pixels,
  and redraws after processing. The [LV2 probe](validation/src/lv2.rs)
  loads the public C interface with separate, in-place, and crossed
  ports. It changes transport mid-block and checks state with a URI
  map at creation, at save and restore only, and absent throughout.
  [Both host widths](CONTRIBUTING.md#32-bit-hosts) run these checks.
- **Rack** — The [SDK host](validation/rack.cpp) checks polyphony,
  control voltages, and bypass. The [panel check](validation/rack_display.cpp)
  compares pixels in all three lanes on a NanoVG framebuffer. It uses
  Apple’s software OpenGL renderer or a hidden GLFW window on Linux.
  Follow the [Rack setup](CONTRIBUTING.md#vcv-rack-2) to enable it.
- **macOS** — The host checks five bundle property lists including the
  embedded extension. AUv2 registration is process-local. Even headless,
  the host resolves the factory with `NSBundle.classNamed` and pulls
  128-frame blocks at 48 kHz through both callback scopes. A silent block
  must give way to exact stereo samples. With `--gui` it measures a spare
  view, then checks the Metal surface on attach, resize and reopen.

### Exercise the Mac editor and AUv3

In a graphical session, run both examples.

```sh
cargo run --locked -p rs-meter-editor --example host
cargo run --locked -p rs-meter-auv3 --example auv3_host
```

The [editor host](editor/examples/host.rs) exercises mouse and keyboard
controls, switches between light and dark, hides, resizes, and reopens
the window. Append `--` followed by an existing
directory to capture that window. The example smooths the square edges
of the test signal so all three traces fit their lanes. The reference
comparison uses the original samples.

The [AUv3 host](auv3/examples/auv3_host.rs) opens the editor before creating
the unit, resizes it, and checks for leftover views after close and reopen.
It exercises the default preset, stereo declaration, render block, buffer
ownership, crossed planes, reallocation, bypass, and all seven rates in
process. Append `-- --headless` to skip its window. Neither test requires
a DAW or an audio device.

### Check with external hosts

For a local Mac build, run [clap-validator](https://github.com/free-audio/clap-validator)
and [pluginval](https://github.com/Tracktion/pluginval) on the packaged
bundles.

```sh
clap-validator validate -j 1 "$PWD/dist/rsMeter.clap"
pluginval --strictness-level 10 --validate "$PWD/dist/rsMeter.vst3"
```

The single worker keeps the CLAP timing checks from competing with each
other. Version 0.4.1 skips optional features such as parameters, note
ports, preset discovery, and configurable audio ports. The native test
host checks the fixed stereo layout.

For an **out-of-process AUv3 check**, launch the Mac app containing the
extension you want to test. Confirm that the first command lists that
specific build before running the second.

```sh
pluginkit -m -i com.github.robhanlon22.rsMeter.app.auv3 -v
auval -v aufx EOM3 rsAw -oop -strict -r 2 -stress 30
```

Expect the explicit channel pair `[2, 2]` and two passing iterations.
The in-process example alone cannot verify system discovery.

## Updating dependency notices

After a dependency change, use cargo-about 0.9.3 to generate notices in
`target/`. Review the differences before committing. The separate
[credits](THIRD_PARTY.md) cover adapted sources and the private crates
excluded by [about.toml](xtask/notices/about.toml).

```sh
mkdir -p target
cargo about generate --locked --workspace --config xtask/notices/about.toml \
  xtask/notices/licenses.hbs -o target/DEPENDENCIES.txt
python3 - <<'PY'
from pathlib import Path
text = Path("target/DEPENDENCIES.txt").read_text()
lines = (line.rstrip() for line in text.splitlines())
Path("DEPENDENCIES.txt").write_text("\n".join(lines).rstrip() + "\n")
PY
git diff -- DEPENDENCIES.txt
```
