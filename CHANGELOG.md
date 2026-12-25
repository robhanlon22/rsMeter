# Changelog

## 0.1.0

- Ported the stereo analysis and scoring from Chris Johnson’s [Airwindows Meter 0.6.5](https://github.com/airwindows/Meter/tree/e006fcdf31dd1e871102eca171b399094a48d301) to Rust.
- Added a resizable GPUI editor with zero-crossing, peak and slew lanes, hold, reset and a compact score view.
- Added a standalone app for silent WAV analysis and optional monitoring of the default input.
- Added CLAP and VST3 on macOS, Windows and Linux, plus AUv2 and experimental AUv3 on macOS. The plug-ins pass stereo samples through unchanged and report zero latency.
- Corrected the right bass marker and defined behavior for silence and non-finite inputs. See [porting notes](PORTING.md) for the full comparison.
