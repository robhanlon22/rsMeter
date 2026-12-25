//! Smoke tests for trusted, locally packaged rsMeter binaries. No audio device or DAW.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Exercise the AUv2 C ABI")]
mod au;
#[expect(
    unsafe_code,
    reason = "Load the test CLAP library and lend a native window"
)]
mod clap;
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Construct an AppKit test window")]
mod mac;
#[cfg(target_os = "macos")]
use mac::Window;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use x11::Window;
#[cfg(windows)]
#[expect(unsafe_code, reason = "Construct a Win32 test window")]
mod win;
#[cfg(windows)]
use win::Window;
#[expect(unsafe_code, reason = "Exercise the VST3 module and COM interfaces")]
mod vst;

use anyhow::Result;
use std::path::PathBuf;

mod input;
use input::{N, RATES, samples};

fn main() -> Result<()> {
    let gui = std::env::args().skip(1).any(|arg| arg == "--gui");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../dist")
        .canonicalize()?;
    #[cfg(target_os = "macos")]
    let native = |ext| root.join(format!("rsMeter.{ext}/Contents/MacOS/rsMeter"));
    #[cfg(not(target_os = "macos"))]
    let native = |ext: &str| {
        if ext == "clap" {
            return root.join("rsMeter.clap");
        }
        let (system, suffix) = if cfg!(windows) {
            ("win", "vst3")
        } else {
            ("linux", "so")
        };
        let arch = match std::env::consts::ARCH {
            "aarch64" if cfg!(windows) => "arm64",
            arch => arch,
        };
        root.join(format!(
            "rsMeter.vst3/Contents/{arch}-{system}/rsMeter.{suffix}"
        ))
    };
    clap::check(&native("clap"), gui)?;
    vst::check(&native("vst3"), gui)?;
    #[cfg(target_os = "macos")]
    au::check(&native("component"), gui)?;
    Ok(())
}
