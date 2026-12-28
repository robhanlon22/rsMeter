# Changelog

For a numbered build, use the `rsMeter-N.tar.gz` source file on the
[release page](https://github.com/robhanlon22/rsMeter/releases) and
[build locally](README.md#build). The earlier 0.x entries use the version
numbers from those checkouts.

## [v130](https://github.com/robhanlon22/rsMeter/releases/tag/v130) — 2026-12-28

- The [guide](https://robhanlon22.github.io/rsAirwindows/meter/) follows
  a drum hit across Zero cross, Peak, and Slew and shows how to compare
  two mixes. The measurements and scoring are unchanged.

## [v129](https://github.com/robhanlon22/rsMeter/releases/tag/v129) — 2026-12-27

- On smaller displays the AUv2 editor opens with room for the host and
  remembers the size you choose. AUv2 accepts input callbacks and
  connections on global or input scope.

## [v128](https://github.com/robhanlon22/rsMeter/releases/tag/v128) — 2026-12-27

- The plot follows the window appearance, even on **Hold**. The score
  and buttons move beside or below the signal. At compact sizes they
  replace the scale. Press Tab to reach **Hold** and **Reset**, then
  Enter or Space to activate the button.
- In a Rust view, pass `Paper::Light` or `Paper::Dark` before the draw
  callback in [`Sweep::paint`](plot/src/lib.rs). Changing appearance
  preserves the measured values.

## [v124](https://github.com/robhanlon22/rsMeter/releases/tag/v124) — 2026-12-26

- If you compare mixes by score, use the same build for both. With
  [Meter 0.6.8](https://github.com/airwindows/Meter/tree/abb9b21bc19a64fbe10612266fec32a0e0507684),
  the [score](PORTING.md#score-since-020) includes the current
  measurement window. The meter counts how often the running balance
  rises or holds steady. It now limits increases for that count and
  uses the uncapped balance to calculate the score. The lowest
  displayed score is 1.
- Stereo measurements, audio pass-through, and plug-in identities
  remain unchanged.

## [v122](https://github.com/robhanlon22/rsMeter/releases/tag/v122) — 2026-12-26

- The [Meter 0.6.7](https://github.com/airwindows/Meter/tree/003b2b3f14ce047c5ae286003daa1ce457524be9)
  ribbon cursor shows where dots cluster. Watch its stripes and width
  in the app, desktop plug-ins, and Rack module.
- Slew dots keep their measured height on sharp transients. Near silence,
  faint peak dots and the level line disappear. The score, measurements,
  and audio pass-through are unchanged.

## [v120](https://github.com/robhanlon22/rsMeter/releases/tag/v120) — 2026-12-26

- AUv3 now uses the rsAirwindows render buffers, buses, factory preset,
  and extension entry point. rsMeter still negotiates stereo audio, reads
  the host transport, and measures the signal.
- The [AUv3 host](PORTING.md#exercise-the-mac-editor-and-auv3) now tests
  opening the editor before the audio unit exists, resizing it, and
  reopening it. Desktop builds and native verification use the same
  architecture selection as the other rsAirwindows projects.

## [v119](https://github.com/robhanlon22/rsMeter/releases/tag/v119) — 2026-12-26

- Linux hosts can load an LV2 analyzer with an X11 editor. The optional
  time input follows playback changes within a processing block.
- [Meter for VCV Rack 2](rack/README.md) adds a live sweep, polyphonic
  through ports, channel selection, a hold gate, and a reset trigger on
  Apple silicon and x86-64 Linux.
- [32-bit x86 hosts](CONTRIBUTING.md#32-bit-hosts) can load CLAP and VST3
  on Windows and Linux, plus LV2 on Linux. All include the meter editor.

## [v118](https://github.com/robhanlon22/rsMeter/releases/tag/v118) — 2026-12-25

- Numbered releases now include a source archive that gives the app and
  plug-ins the same build number.
- The [rsMeter guide](https://robhanlon22.github.io/rsAirwindows/meter/)
  moved to the rsAirwindows manual. The
  [Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/) stays
  with rsMeter.
- Shared native code handles editor attachment, the VST3 factory, and
  AUv2 host callbacks. The analyzer, score, plug-in IDs, and zero-latency
  stereo pass-through are unchanged.

## 0.3.1

- Fixed AUv2 hosts failing to open the editor when they look up the view
  factory through the component bundle. In Ableton Live, clicking the
  wrench could leave the window closed.
- The score, audio path, saved settings, and plug-in IDs are unchanged.

## 0.3.0

- Reduced the work per stereo sample and sped up score replay when
  reopening the editor. Scores and measurements match 0.2.0.
- Fixed channel duplication in AUv2 and AUv3 when a host reuses a buffer
  on the opposite channel. AUv3 also checks both inputs before accepting
  a block.
- The WAV reader handles integer and floating-point files without a boxed
  decoder. Plug-in IDs, saved settings, controls, and zero latency are
  unchanged.

## 0.2.0

- Ported Chris Johnson’s [scoring update](https://github.com/airwindows/Meter/commit/103a75799695c387063ec824160b259453574854).
  The score now accounts for the spread of dark dots across the ribbon
  and gives quiet parts of a fade more weight. Use the same version of
  rsMeter for both passes when comparing mixes.
- Matched the size and position of the ribbon dots to their intensity and
  softened the pulse of the score marker.
- Stereo measurements, plug-in IDs, pass-through, and zero latency are
  unchanged.

## 0.1.0

- Ported the stereo analysis and score from Chris Johnson’s
  [Airwindows Meter 0.6.5](https://github.com/airwindows/Meter/tree/e006fcdf31dd1e871102eca171b399094a48d301)
  to Rust.
- Added a resizable GPUI editor with zero-crossing, peak, and slew lanes,
  hold, reset, and a compact score view.
- Added a standalone app for silent WAV analysis and optional monitoring
  of the default input.
- Added CLAP and VST3 on macOS, Windows, and Linux, plus AUv2 and
  experimental AUv3 on macOS. The plug-ins pass stereo samples through
  unchanged and report zero latency.
- Corrected the right bass marker and defined behavior for silence and
  non-finite samples. See the [porting notes](PORTING.md).
