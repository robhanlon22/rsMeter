# rsMeter

rsMeter is a stereo audio meter for comparing the level and attack of
sounds in a mix. Three traces share a timeline so you can see why two
drum hits with the same peak level can sound different. **Peak** shows
how high the signal reaches, **Slew** shows how abruptly it changes,
and **Zero cross** shows how long it stays on one side of zero.

Use the plug-in to watch a track or a whole mix while you listen.
It passes both channels through unchanged and adds no delay. The
standalone app measures a WAV file or live input silently. In VCV Rack 2,
you can follow one voice of a chord while all the voices pass through.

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

rsMeter ships as source code. To try it outside your recording software,
build the app. To listen while you measure, use the
[plug-in build](#install-a-plug-in) with the same tools.

Download `rsMeter-N.tar.gz` from the
[latest source release](https://github.com/robhanlon22/rsMeter/releases/latest)
and extract it. `N` is the build number. You can also clone the repository.
A clone or GitHub’s automatic source archive reports build `0`.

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

Cargo downloads the dependencies on the first build. The finished app
is in `dist/`. You can open it there.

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

Read down the three lanes to compare the same moment in both channels.
Each column covers about 43 milliseconds. In the screenshot, the four
falling lines in **Zero cross** line up with rising peaks below them.
The signal gets stronger as the gaps between zero crossings grow.

| Lane | What to look for |
| --- | --- |
| **Zero cross** | The waveform stays above or below zero longer when the dots fall. The frequency marks help with simple tones. |
| **Peak** | Each dot shows the largest sample magnitude in one channel. Red streaks mark peaks near full scale. |
| **Slew** | The higher the dot, the bigger the jump between two adjacent samples. A sharp step can put a dot above the lane. |

To compare two drum hits, solo the track and find their peaks in the
middle lane. Follow each peak straight down to **Slew**. The higher
slew dot marks the sharper change, even if the peaks match.

Widen the window to see more history. The [meter guide](https://robhanlon22.github.io/rsAirwindows/meter/#score)
explains the striped cursor, the score, and how to compare two mixes.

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

Reopen your recording software, rescan for plug-ins, and look for
**rsMeter** under **rsAirwindows**. You can install Chris’s Meter
alongside it. Click the plot to hold the sweep while the audio plays.
If you stop playback partway through a song, the sweep can pause
automatically. Click to reverse that behavior or double-click to clear
the display and follow playback again.

## Verify and contribute

To use the [analyzer](meter/) in another Rust program, start with the
[Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/). The
analyzer has no runtime dependencies. For details on timing, scoring,
and the comparison with Chris’s C++ implementation, see the
[porting notes](PORTING.md). The [contributor guide](CONTRIBUTING.md)
covers the desktop editor, tests, and native host checks.

[rsAirwindows](https://github.com/robhanlon22/rsAirwindows) provides
individual effects for shaping the sound. [Consolidated](https://github.com/robhanlon22/rsAirwindowsConsolidated)
lets you switch between them in one plug-in.

## Credits

Chris Johnson designed Meter and its scoring system.

[Airwindows](https://www.airwindows.com/) ·
[YouTube](https://www.youtube.com/user/airwindows) ·
[Bluesky](https://bsky.app/profile/airwindows.com) ·
[GitHub](https://github.com/airwindows) ·
[Bandcamp](https://airwindows.bandcamp.com/)

[MIT license](LICENSE) · [Credits](THIRD_PARTY.md) ·
[Dependency notices](DEPENDENCIES.txt)
