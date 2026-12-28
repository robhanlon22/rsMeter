# rsMeter for developers

The [rs_meter crate](https://robhanlon22.github.io/rsMeter/api/rs_meter/)
measures a stereo signal without changing the samples. To analyze
a file, feed pairs of samples to
[Analyzer](https://robhanlon22.github.io/rsMeter/api/rs_meter/struct.Analyzer.html).
For a live display, use
[Meter](https://robhanlon22.github.io/rsMeter/api/rs_meter/struct.Meter.html)
to collect measurements while the editor reads them at its own pace.

<h2 id="signal-path">Follow a measurement</h2>

1. The [analyzer](https://github.com/robhanlon22/rsMeter/blob/main/meter/src/analyzer.rs)
   follows both input channels while the host passes the audio through
   unmodified. At 48 kHz each window spans 2,048 samples per channel.
   The peak reading is the square root of the largest absolute sample.
   Square it to get the peak amplitude. A reading of `0.5` means a peak
   of `0.25`.
2. The [stream](https://github.com/robhanlon22/rsMeter/blob/main/meter/src/stream.rs)
   stores nine measurements per channel in a history buffer. The buffer
   already has space for them, so the audio callback can keep running
   while the editor reads.
3. The [scorer](https://github.com/robhanlon22/rsMeter/blob/main/meter/src/score.rs)
   turns each pair of readings into one column. The
   [GPUI view](https://github.com/robhanlon22/rsMeter/blob/main/editor/src/view.rs)
   reads each measurement and draws the sweep. The analyzer keeps
   measuring when you close the editor.

Resizing changes how many columns you see. The score always uses a
1,280-column cycle. The [ribbon cursor](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md#ribbon-cursor)
shows how the dots are distributed across the rows used to calculate
the score.

Reopening the editor replays up to about 220 seconds of measurements.
See the [history and replay notes](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md#history-and-replay)
for what happens after a longer pass.

<h2 id="test">Check a change</h2>

Start with the [build tools](https://robhanlon22.github.io/rsAirwindows/meter/start/#build)
and a full Git clone. The comparison uses the original Meter source from
Git history on Linux and macOS. Install Python 3.11 or later and a C++20
compiler on those systems.

```sh
cargo xtask check
cargo xtask test
```

The reference test covers both precisions at seven sample rates. It
compares the analyzer’s readings bit for bit and allows for floating-point
rounding in the display calculations. Windows uses the recorded fixture.
See [porting notes](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md)
for the exact tolerances and intentional differences.

<h2 id="host">Test the packaged plug-ins</h2>

Build the full desktop set so the test host can find every format in
`dist/`. The second command opens the editors. Omit `--gui` for a
headless check.

```sh
cargo xtask package
cargo xtask verify --gui
```

For the separate AUv3 host and external validator commands, see
[verification](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md#verification).

On Linux, install Lilv’s command-line tools and add `--lv2-info` to the
verification command to check audio and time ports, state, and UI metadata.
For a 32-bit x86 host on Windows or Linux, pass `--i686` to both commands.
The [Rack host](https://robhanlon22.github.io/rsAirwindows/meter/rack/#build)
checks polyphonic pass-through, hold, and reset with the SDK.

<h2 id="contribute">Contribute</h2>

- Follow the [contributing guide](https://github.com/robhanlon22/rsMeter/blob/main/CONTRIBUTING.md)
  to run local checks.
- [Compare the measurements](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md#compare-measurements-with-the-original)
  with Chris’s original before making a change to the analyzer.
- See the [manual build instructions](https://github.com/robhanlon22/rsAirwindowsDocs)
  to edit a page or preview the site locally.

<h2 id="credits">Sources and credits</h2>

Chris Johnson created [Airwindows Meter](https://github.com/airwindows/Meter).
See the [MIT license](https://robhanlon22.github.io/rsAirwindows/meter/LICENSE.txt)
and [third-party notices](https://github.com/robhanlon22/rsMeter/blob/main/THIRD_PARTY.md)
for rsMeter.
