# rsMeter

Independent Rust port of Chris Johnson’s [Airwindows Meter](https://github.com/airwindows/Meter).
Stereo peak, slew and longest zero-crossing interval measurements with a scrolling history and Meter’s original scoring system. Plug-ins pass audio through unchanged with no latency; the standalone app analyzes WAV files or live input without audio output. The VCV Rack module measures a selected stereo voice.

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

From the workspace root:

```sh
cargo xtask package app
```

Standalone app in `dist/`; see the [measurement reference](https://robhanlon22.github.io/rsAirwindows/meter/).

## Install a plug-in

Run `cargo xtask package` or [build one format](CONTRIBUTING.md#build-a-format).
Install according to [INSTALL.txt](INSTALL.txt). Vendor **rsAirwindows**, name **rsMeter**.

- [i686](CONTRIBUTING.md#32-bit-hosts): Windows and Linux 32-bit x86 hosts.
- [VCV Rack 2](https://robhanlon22.github.io/rsAirwindows/meter/rack/): separate Apple silicon and x86-64 Linux build; see [build instructions](rack/README.md).

## Verify and contribute

The [Rust analyzer](meter/) has no runtime dependencies. See the
[porting notes](PORTING.md) for timing, scoring, and comparisons with
Chris’s C++, and [Contributing](CONTRIBUTING.md) for tests and host checks.

## Credits

Chris Johnson designed Meter and its scoring system.

[Airwindows](https://www.airwindows.com/) · [Patreon](https://www.patreon.com/airwindows) ·
[YouTube](https://www.youtube.com/user/airwindows) ·
[Bluesky](https://bsky.app/profile/airwindows.com) ·
[GitHub](https://github.com/airwindows) ·
[Bandcamp](https://airwindows.bandcamp.com/)

[MIT license](LICENSE) · [Credits](THIRD_PARTY.md) ·
[Dependency notices](DEPENDENCIES.txt)
