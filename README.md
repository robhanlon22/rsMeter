# rsMeter

> [!IMPORTANT]
> **rsMeter is an experimental, independent Rust port of [Airwindows Meter](https://github.com/airwindows/Meter).**
>
> Chris Johnson designed Meter and its distinctive way of looking at music.
> All credit for the original goes to him.
> **[Support Chris on Patreon](https://www.patreon.com/airwindows)** to help
> him keep developing and sharing Airwindows.
>
> [Airwindows](https://www.airwindows.com/) · [YouTube](https://www.youtube.com/user/airwindows) ·
> [Bluesky](https://bsky.app/profile/airwindows.com) · [GitHub](https://github.com/airwindows) ·
> [Bandcamp](https://airwindows.bandcamp.com/)

rsMeter shows how bass, peaks and transients move together. Put it on a
stereo track or your mix bus. It passes the samples through unchanged and
adds zero latency. You can also open a WAV or monitor an input in the
standalone app.

[Manual](https://robhanlon22.github.io/rsAirwindows/meter/) ·
[Get started](https://robhanlon22.github.io/rsAirwindows/meter/start/) ·
[Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/) ·
[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md)

![rsMeter showing zero-crossing, peak and slew measurements from a stereo test signal](https://robhanlon22.github.io/rsAirwindows/meter/rsMeter.png)

The analyzer, score and sweep are written in Rust. The standalone app and
DAW plug-ins draw the same [GPUI](https://gpui.rs) view. The
[VCV Rack module](https://robhanlon22.github.io/rsAirwindows/meter/rack/)
draws the same measurements on its panel.
rsMeter shares the native window, plug-in adapters and build tools with
[rsAirwindows](https://github.com/robhanlon22/rsAirwindows) and has its own
plug-in IDs and releases. The analyzer has no runtime dependencies. You can
build every format without a JUCE checkout, original Meter binary or SDK
submodules. The optional Rack build uses the Rack 2 SDK.

| Host | Formats |
| --- | --- |
| macOS | CLAP, VST3, AUv2 and AUv3 |
| Windows, including 32-bit x86 hosts | CLAP and VST3 |
| Linux, including 32-bit x86 hosts | CLAP, VST3 and LV2 |
| VCV Rack 2 on Apple silicon or x86-64 Linux | Meter with 16-channel through ports, hold gate and reset trigger |

## Read the sweep

The cursor moves right by one column about every 43 ms. Wider windows
show more history. Each column holds measurements from both channels.

| Lane | What to look for |
| --- | --- |
| **Zero cross** | Longer gaps between sign changes reach lower on the scale. Watch where the bass settles. The Hz labels are a guide for simple waves. |
| **Peak** | The loudest sample in the window sets the height of each dot. Streaks at the top flag sustained peaks near full scale. |
| **Slew** | Larger changes from sample to sample reach higher. Compare an attack here with its height in the peak lane. |

The moving bars and flashes show how closely the three measurements
line up. The ribbon across the top tracks their balance over time.
Chris’s **Score** tends to fall when the bars line up and the dark dots
spread evenly across the height of the ribbon. A dash means the score
is undefined or still at least 1,000. The score has no loudness units.
For a fair comparison, use the same version of rsMeter, reset before
each pass and play the same passage.

- **Click the plot** or choose **Hold** to freeze measurement. Click again
  to resume. In a DAW that reports a stopped playhead past the start, the
  meter pauses automatically. Clicking inverts that transport behavior.
- **Double-click the plot** or choose **Reset** to clear the sweep and score
  and return to following the transport. The plug-in always passes audio.
- **Resize** to change the history span. A very small window emphasizes
  the score and balance color. Click and double-click still work.

## Build

For a numbered build, download `rsMeter-N.tar.gz` from the
[latest release](https://github.com/robhanlon22/rsMeter/releases/latest)
and extract it. The app and plug-ins report that release number. Git
clones and GitHub’s automatic source archives use development version 0.

For a prebuilt ZIP or Rack module, sign in to GitHub and check **Artifacts** on a successful
[manual build on main](https://github.com/robhanlon22/rsMeter/actions/workflows/rust.yml?query=branch%3Amain+event%3Aworkflow_dispatch).
Artifacts expire after seven days. Extract the entire desktop ZIP and follow
[INSTALL.txt](INSTALL.txt).

Use [rustup](https://rustup.rs/) and the native build tools for your platform.
[rust-toolchain.toml](rust-toolchain.toml) selects Rust 1.101.0 for this
checkout. On macOS use the Xcode command line tools. On Windows use the
MSVC C++ build tools and Windows SDK. On Ubuntu install the packages in
the [Linux build step](.github/workflows/rust.yml).

In the extracted folder or at the root of a clone, run

```sh
cargo xtask package
```

The first build downloads the locked crates, including one pinned revision
of rsAirwindows. The command builds for the current machine in
`dist/` and leaves plug-in search paths alone. To pick a format, run
`cargo xtask package clap`, `vst3`, `app`, `lv2` (Linux) or `au` (macOS). Append
`--debug` for a development build in `dist/debug/`.

For **32-bit x86 hosts**, install the [i686 build prerequisites](CONTRIBUTING.md#32-bit-hosts)
and run `cargo xtask package --i686` on Windows or Linux. The plug-ins go to
`dist/i686/`. The standalone app stays 64-bit.

For **VCV Rack 2**, set `RACK_DIR` to an unpacked
[Rack SDK](https://vcvrack.com/manual/Building) and run
`cargo xtask package rack`. Follow the [Rack guide](rack/README.md) to
install the `.vcvplugin`, select a channel and patch the CV controls.

## Run the app

Open `dist/rsMeter.app` on macOS, `dist/rsMeter.exe` on Windows or
`dist/rsMeter` on Linux. The window title shows the build number.
Run the executable with `--version` to print it without opening a window.
For a quick development run with a file, use
`cargo run --locked -p rs-meter-app -- path/to/file.wav`.

Drop a WAV on the window or choose **Open WAV**. The file advances at
its own sample rate, silently. **Start input** opens the default audio
input only when you ask. **Stop** releases it. Both sources use the first
two channels and duplicate mono. The app has no audio output.

Use **H** for hold and **R** for reset. Use **⌘O** on macOS or **Ctrl+O**
on Linux and Windows for the file picker.

## Install a plug-in

Quit your host. Copy the whole `dist/rsMeter.clap` or `dist/rsMeter.vst3`
file or bundle to the matching folder. Create the folder if needed.

| Platform | CLAP | VST3 |
| --- | --- | --- |
| macOS | `~/Library/Audio/Plug-Ins/CLAP/` | `~/Library/Audio/Plug-Ins/VST3/` |
| Windows | `%LOCALAPPDATA%\Programs\Common\CLAP\` | `%LOCALAPPDATA%\Programs\Common\VST3\` |
| Linux | `~/.clap/` | `~/.vst3/` |

On Linux, copy the entire `rsMeter.lv2` directory to `~/.lv2/`. The editor
uses X11. The optional transport input lets a host pause the meter with
the playhead. Without host time the meter runs freely.

Choose the build that matches the host process. Keep different architectures
in separate search paths if you use both.

On macOS, copy `dist/rsMeter.component` to
`~/Library/Audio/Plug-Ins/Components/` for AUv2. The app bundle also
contains an experimental AUv3 extension. Keep it inside the app.
The Mac bundles target macOS 14 or later and use local ad-hoc signatures
without notarization.

Reopen your DAW, rescan if necessary and look for **rsMeter** under
**rsAirwindows**. The distinct IDs let it coexist with Chris’s Meter.

## Verify and contribute

Run `cargo xtask check` for lint. In a full clone, `cargo xtask test`
compares the Rust port with the original C++ and recorded measurements.
In a source archive, `cargo test --locked --workspace --all-features`
uses the recorded measurements. After packaging, use
`cargo xtask verify --gui` to open the plug-ins in a small native host.
The [contributor guide](CONTRIBUTING.md) lists prerequisites. See
[porting notes](PORTING.md) for the original measurements, differences,
test coverage and limits.

Released under the [MIT license](LICENSE). See [credits](THIRD_PARTY.md)
and [dependency notices](DEPENDENCIES.txt).
