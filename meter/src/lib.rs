//! The stereo analyzer and display mathematics of Chris Johnson's Airwindows Meter.
//!
//! The audio path only observes samples. All scoring, history layout and rendering
//! can run independently of the host's real-time callback.
#![forbid(unsafe_code)]

mod analyzer;
mod score;
mod stream;

pub use analyzer::{Analyzer, Frame, InvalidRate, Precision, Reading};
pub use score::{Balance, Beam, Column, Dots, Scorer};
pub use stream::{HISTORY, Meter, Monitor, Reader, Transport};

/// Valid host rates in Hz, including fractional rates.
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
/// Audio Component version shared by AUv2, AUv3 and local host registration.
/// The high 16 bits store the major version, followed by one byte each for minor and patch.
pub const AU_VERSION: u32 = {
    let (Ok(major), Ok(minor), Ok(patch)) = (
        u16::from_str_radix(env!("CARGO_PKG_VERSION_MAJOR"), 10),
        u8::from_str_radix(env!("CARGO_PKG_VERSION_MINOR"), 10),
        u8::from_str_radix(env!("CARGO_PKG_VERSION_PATCH"), 10),
    ) else {
        panic!("rsMeter version exceeds the Audio Component version field");
    };
    let [hi, lo] = major.to_be_bytes();
    u32::from_be_bytes([hi, lo, minor, patch])
};
