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

Download `rsMeter-N.tar.gz` from the
[latest source release](https://github.com/robhanlon22/rsMeter/releases/latest)
and extract it, or clone the repository. `N` is the build number.
A Git checkout or GitHub’s automatic source archive reports build `0`.

Install [rustup](https://rustup.rs/) and the tools for your platform.
[The toolchain file](rust-toolchain.toml) selects Rust 1.101.0.

| Platform | Build tools | Desktop plug-ins |
| --- | --- | --- |
| macOS 14 or later | [Xcode Command Line Tools](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools/) | CLAP, VST3, AUv2, experimental AUv3 |
| Windows | Visual Studio Build Tools with **Desktop development with C++** and the Windows SDK | CLAP, VST3 |
| Linux | C++ compiler and [Linux build dependencies](CONTRIBUTING.md#linux-build-dependencies) | CLAP, VST3, LV2 |

From the folder containing `Cargo.toml`, build the standalone app or
skip to the [plug-in build](#install-a-plug-in).

```sh
cargo xtask package app
```

Open `dist/rsMeter.app` on macOS,
`dist/rsMeter.exe` on Windows, or
`dist/rsMeter` on Linux. The [meter guide](https://robhanlon22.github.io/rsAirwindows/meter/)
explains the traces, the cursor, and the score.

## Install a plug-in

Run `cargo xtask package` to build the app and all desktop plug-ins for
your platform, or [build one format](CONTRIBUTING.md#build-a-format).
Copy the files listed in [INSTALL.txt](INSTALL.txt), then rescan for
**rsMeter** under **rsAirwindows**.

For a **32-bit x86 host** on Windows or Linux, use the
[i686 build](CONTRIBUTING.md#32-bit-hosts). Match the host’s architecture,
regardless of the audio sample format.

For [VCV Rack 2](https://robhanlon22.github.io/rsAirwindows/meter/rack/)
on Apple silicon or x86-64 Linux, [build the Rack package](rack/README.md)
separately.

## Verify and contribute

The [Rust analyzer](meter/) has no runtime dependencies. See the
[porting notes](PORTING.md) for timing, scoring, and comparisons with
Chris’s C++, and [Contributing](CONTRIBUTING.md) for tests and host checks.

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
