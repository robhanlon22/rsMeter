# rsMeter

rsMeter plots **peak, slew, and zero crossings** on one timeline. Two drum
hits can peak at the same level yet have very different attacks. Find each
hit in **Peak**, then look straight down at **Slew** to see how sharply the
signal changed. The **Zero cross** lane above them helps you follow the
bass underneath.

Inspect a WAV or live input in the standalone app, insert the plug-in on
a stereo track, or patch the meter into VCV Rack 2. The DAW plug-ins pass
both channels through unchanged and report zero samples of latency.

This is an experimental, independent Rust port of Chris Johnson’s
[Airwindows Meter](https://github.com/airwindows/Meter).
[Support Chris on Patreon](https://www.patreon.com/airwindows).

[Manual](https://robhanlon22.github.io/rsAirwindows/meter/) ·
[Get started](https://robhanlon22.github.io/rsAirwindows/meter/start/) ·
[Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/) ·
[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="editor/rsMeter-light.png">
  <img alt="Four falling Zero cross traces line up with rising peaks below a blue ribbon and its striped cursor" src="docs/manual/rsMeter.png">
</picture>

## Build

Download `rsMeter-N.tar.gz` from the
[latest source release](https://github.com/robhanlon22/rsMeter/releases/latest)
and extract it, or clone the repository. `N` is the build number.
A Git checkout or GitHub’s automatic source archive reports build `0`.

Install [rustup](https://rustup.rs/) and the tools for your platform.
[The toolchain file](rust-toolchain.toml) selects Rust 1.101.0.

- **macOS 14 or later** — [Xcode Command Line Tools](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools/).
- **Windows** — Visual Studio Build Tools with **Desktop development with C++**
  and the Windows SDK.
- **Linux** — a C++ compiler and the [Linux build dependencies](CONTRIBUTING.md#linux-build-dependencies).

From the folder containing `Cargo.toml`, build the standalone app.

```sh
cargo xtask package app
```

The first build fetches the locked dependencies, including the pinned
[rsAirwindows](https://github.com/robhanlon22/rsAirwindows) crates.
It writes to `dist/` and leaves your plug-in folders alone.

## Run the app

1. Open `dist/rsMeter.app` on macOS, `dist/rsMeter.exe` on Windows, or
   `dist/rsMeter` on Linux. The title shows the build number.
2. Drop a WAV onto the window or choose **Open WAV** (⌘O on macOS,
   Ctrl+O elsewhere). The file advances silently at its own sample rate.
3. Press **H** to hold an attack. Press **H** again to continue from the
   same point. **R** clears the trace and score. To start over, reopen the
   file.

At **Finished**, the last sweep stays on screen. To measure the default
audio input, choose **Stop** if a file is running, then **Start input**.
**Stop** releases the device. Both sources use the first two channels and
duplicate mono. The app has no audio output.

## Read the sweep

Each column covers about 43 ms of both channels. In the screenshot,
follow one of the four falling **Zero cross** traces. The level rises
in **Peak** as the gaps between sign changes grow longer. Widen the
window to see more history. At small sizes the score and colors take
the place of the scales.

| Lane | What a dot tells you |
| --- | --- |
| Zero cross | Longer gaps between sign changes land lower. The frequency labels are a guide for simple tones. |
| Peak | The highest absolute sample sets the height. Red streaks flag peaks close to full scale. |
| Slew | Larger changes between adjacent samples land higher. A sharp step can put a dot above the Slew lane. |

The striped cursor on the top ribbon shows where the dark dots cluster.
Darker stripes mark rows with more weight. As the dots spread more evenly,
the cursor widens. An even spread and alignment of the three flashing bars
tend to lower the [score](https://robhanlon22.github.io/rsAirwindows/meter/#score).
The score also rewards sustained builds, limiting how quickly rising
progress tracks increases in the underlying measurement.

The score has no loudness units. A dash means it’s undefined or at least
1,000. To compare mixes, use the same version, reset before each pass,
and play the same passage for the same duration.

## Install a plug-in

Run `cargo xtask package` to build the app and all desktop plug-ins for
your platform. To build just one, see the [build commands](CONTRIBUTING.md#build-a-format).
[INSTALL.txt](INSTALL.txt) lists the files to copy and where they go.

| Platform | Desktop plug-ins |
| --- | --- |
| macOS 14 or later | CLAP, VST3, AUv2, and experimental AUv3 |
| Windows | CLAP and VST3 |
| Linux | CLAP, VST3, and LV2 |

For a **32-bit x86 host** on Windows or Linux, use the
[i686 build](CONTRIBUTING.md#32-bit-hosts). Match the host process even
when a 64-bit host uses 32-bit samples.

For [VCV Rack 2](https://robhanlon22.github.io/rsAirwindows/meter/rack/)
on Apple silicon or x86-64 Linux, [build and patch the Rack module](rack/README.md)
separately. You can watch one voice while all 16 channels pass through.

In a DAW, look for **rsMeter** under **rsAirwindows**. Its own plug-in IDs
let it coexist with Chris’s Meter. Click the plot to hold the sweep while
the audio continues. A stopped playhead past the start can hold it
automatically. Clicking reverses that behavior. Double-click to clear
the display and follow playback again.

## Verify and contribute

The [analyzer](meter/) has no runtime dependencies. The app and desktop
plug-ins share a [GPUI](https://gpui.rs) editor. Rack draws the same sweep
with NanoVG.

The desktop editor uses the same window code as [rsAirwindows](https://github.com/robhanlon22/rsAirwindows),
which offers each effect separately, and [rsAirwindows Consolidated](https://github.com/robhanlon22/rsAirwindowsConsolidated),
which brings them together in one plug-in.

See the [porting notes](PORTING.md) for measurement timing, real-time
constraints, and comparisons with the original C++. The
[contributor guide](CONTRIBUTING.md) covers tests and native host checks.

## Credits

Chris Johnson designed Meter and its scoring system.

[Airwindows](https://www.airwindows.com/) ·
[YouTube](https://www.youtube.com/user/airwindows) ·
[Bluesky](https://bsky.app/profile/airwindows.com) ·
[GitHub](https://github.com/airwindows) ·
[Bandcamp](https://airwindows.bandcamp.com/)

[MIT license](LICENSE) · [Credits](THIRD_PARTY.md) ·
[Dependency notices](DEPENDENCIES.txt)
