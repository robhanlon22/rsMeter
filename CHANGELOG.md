# Changelog

## New plug-in formats

- Linux hosts can load rsMeter as an LV2 analyzer with an X11 editor. Its optional time input follows playback, including stops and starts within one processing block.
- VCV Rack 2 on Apple silicon and x86-64 Linux gets a [Meter module](rack/README.md) with a live sweep, polyphonic through ports, channel selection, hold gate and reset trigger.
- Windows and Linux now build separate 32-bit x86 CLAP and VST3 plug-ins. Linux also builds 32-bit LV2. Each includes the analysis editor.

## Numbered releases

- Each [release](https://github.com/robhanlon22/rsMeter/releases) has a numbered source archive. Build from `rsMeter-N.tar.gz` to see the same number in the app and plug-ins.
- The [rsMeter guide](https://robhanlon22.github.io/rsAirwindows/meter/) is now part of the rsAirwindows manual. The [Rust API](https://robhanlon22.github.io/rsMeter/api/rs_meter/) stays with rsMeter.
- Shared native code now handles editor attachment, the VST3 factory and AUv2 host callbacks. The analyzer, score, plug-in IDs and zero-latency stereo pass-through are unchanged.

## 0.3.1

- Fixed a missing AUv2 editor when the host looks up the view factory through the component bundle. In Ableton Live, clicking the wrench could open no window.
- The score, audio path, saved settings and plug-in IDs are unchanged.

## 0.3.0

- Reduced the work per stereo sample and sped up rebuilding the score when you reopen the editor. Scores and measurements match 0.2.0.
- Fixed cases where reusing a buffer on the opposite channel in AUv2 or AUv3 could duplicate one channel. AUv3 also checks both input channels before accepting a block.
- The standalone WAV reader handles integer and floating-point files without a boxed decoder. Plug-in IDs, saved settings, controls and zero latency are unchanged.

## 0.2.0

- Ported Chris Johnson’s [update to Meter’s score](https://github.com/airwindows/Meter/commit/103a75799695c387063ec824160b259453574854). The score now takes the spread of dark dots across the ribbon into account and gives quiet parts of a fade more weight.
- Matched the size and position of the ribbon dots to their intensity and softened the pulse of the score marker.
- The stereo measurements, plug-in IDs, pass-through audio and zero latency are unchanged. Compare scores using the same version of rsMeter for both passes.

## 0.1.0

- Ported the stereo analysis and scoring from Chris Johnson’s [Airwindows Meter 0.6.5](https://github.com/airwindows/Meter/tree/e006fcdf31dd1e871102eca171b399094a48d301) to Rust.
- Added a resizable GPUI editor with zero-crossing, peak and slew lanes, hold, reset and a compact score view.
- Added a standalone app for silent WAV analysis and optional monitoring of the default input.
- Added CLAP and VST3 on macOS, Windows and Linux, plus AUv2 and experimental AUv3 on macOS. The plug-ins pass stereo samples through unchanged and report zero latency.
- Corrected the right bass marker and defined behavior for silence and non-finite inputs. See [porting notes](PORTING.md) for the full comparison.
