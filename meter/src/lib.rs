//! Stereo measurements and scoring from Chris Johnson’s
//! [Airwindows Meter](https://github.com/airwindows/Meter).
//!
//! The analyzer observes a stream of left and right sample pairs. About every
//! 43 ms it produces a [`Frame`] with one [`Reading`] per channel. The caller
//! owns audio output. This crate has no runtime dependencies.
//!
//! - For a file or a test signal, feed samples directly to [`Analyzer::push`].
//! - For a live host, construct a [`Meter`] before playback. Pass a [`Monitor`]
//!   to each view and [drain completed frames](Reader::drain) there.
//! - To reproduce the display, [advance the scorer](Scorer::advance) once
//!   per frame. Keep each resulting [`Column`] for repainting.
//!
//! # Measure one window
//!
//! Feed a constant signal with a peak amplitude of 0.25 on the left and 1.0
//! on the right. The first window at 48 kHz ends on pair 2,048. The peak
//! field uses the square-root scale of the original display.
//!
//! ```
//! use rs_meter::{Analyzer, Precision};
//!
//! let mut analyzer = Analyzer::new(48_000.0, Precision::Single)?;
//! assert_eq!(analyzer.window_samples(), 2_048);
//! let pair = [0.25, -1.0];
//! for _ in 1..analyzer.window_samples() {
//!     assert!(analyzer.push(pair).is_none());
//! }
//! let [left, right] = analyzer.push(pair).expect("complete window");
//! assert_eq!([left.peak, right.peak], [0.5, 1.0]);
//! # Ok::<(), rs_meter::InvalidRate>(())
//! ```
//!
//! For block processing and display replay, see [`Meter`]. The
//! [porting notes](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md)
//! describe the timing, score, and comparison with the original C++.
#![forbid(unsafe_code)]

mod analyzer;
mod score;
mod stream;

pub use analyzer::{Analyzer, Frame, InvalidRate, Precision, Reading};
pub use score::{Balance, Beam, Column, Dots, RibbonCursor, Scorer};
pub use stream::{HISTORY, Meter, Monitor, Reader, Transport};

/// Sample rates accepted by [`Analyzer::new`] and [`Meter::prepare`], in Hz.
/// Both endpoints and finite fractional rates in between are valid.
pub const SAMPLE_RATES: std::ops::RangeInclusive<f64> = 1_000.0..=1_536_000.0;

/// Host-visible product name.
pub const NAME: &str = "rsMeter";
/// Vendor shared with the independent Rust port of Airwindows.
pub const VENDOR: &str = "rsAirwindows";
/// One factory program, with no sound-changing controls.
pub const PROGRAM: &str = "Default";

/// Stable CLAP ID, in the same namespace as the other Rust ports.
pub const ID: &str = "rsAirwindows.Meter";
/// Big-endian FNV-1a of [`ID`], following rsAirwindows' native ID convention.
pub const KEY: u64 = 0xa5ae_aad8_38fe_962c;
/// Audio Unit subtype from the final four base-36 digits of [`KEY`].
pub const AU_SUBTYPE: &str = "EOMK";
/// A separate subtype lets hosts discover AUv3 alongside the AUv2 component.
pub const AUV3_SUBTYPE: &str = "EOM3";
/// Audio Unit manufacturer shared with rsAirwindows.
pub const AU_MANUFACTURER: &str = "rsAw";
/// Audio Component version for the AUv2 and AUv3 bundles.
/// Build N uses N.0.0, with the release number in the high 16 bits.
pub const AU_VERSION: u32 = match u16::from_str_radix(env!("CARGO_PKG_VERSION_MAJOR"), 10) {
    Ok(number) => (number as u32) << 16,
    Err(_) => panic!("rsMeter version exceeds the Audio Component version field"),
};
