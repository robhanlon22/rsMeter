//! Smoke tests for trusted, locally packaged rsMeter binaries. No audio device or DAW.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Exercise the AUv2 C ABI")]
mod au;
#[expect(
    unsafe_code,
    reason = "Load the test CLAP library and lend a native window"
)]
mod clap;
#[expect(unsafe_code, reason = "Exercise the VST3 module and COM interfaces")]
mod vst;

use airwindows_host_kit::Window;
use anyhow::{Context, Result, ensure};
use std::{path::PathBuf, process::Command};

mod input;
use input::{N, RATES, samples};

// Expected host-visible values are independent of the code under test.
const NAME: &str = "rsMeter";
const VENDOR: &str = "rsAirwindows";
const BUILD: &str = env!("CARGO_PKG_VERSION_MAJOR");

fn editor_parent() -> Result<Window> {
    Window::new(640, 360)
}

// Exclude the changing rate label. This must detect both the first reading at
// 44.1 kHz and the cleared plot before a full window has elapsed at 192 kHz.
#[cfg(target_os = "linux")]
const PLOT: (i16, i16, u16, u16) = (98, 40, 542, 320);

fn main() -> Result<()> {
    let mut gui = false;
    let mut debug = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--gui" => gui = true,
            "--debug" => debug = true,
            _ => anyhow::bail!("unknown verification option {arg}"),
        }
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(if debug { "../dist/debug" } else { "../dist" })
        .canonicalize()?;
    #[cfg(target_os = "macos")]
    airwindows_host_kit::DesktopBundles {
        name: NAME,
        identifier: "com.github.robhanlon22.rsMeter",
        number: BUILD,
        au_subtype: "EOMK",
        auv3_subtype: "EOM3",
        factory: "rsMeterFactory",
        controller: Some("RSMeterViewController"),
    }
    .check(&root)?;
    #[cfg(target_os = "macos")]
    let native = |ext| root.join(format!("{NAME}.{ext}/Contents/MacOS/{NAME}"));
    #[cfg(not(target_os = "macos"))]
    let native = |ext: &str| {
        if ext == "clap" {
            return root.join(format!("{NAME}.clap"));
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
            "{NAME}.vst3/Contents/{arch}-{system}/{NAME}.{suffix}"
        ))
    };
    #[cfg(target_os = "macos")]
    let app = native("app");
    #[cfg(not(target_os = "macos"))]
    let app = root.join(format!("{NAME}{}", std::env::consts::EXE_SUFFIX));
    let version = Command::new(&app)
        .arg("--version")
        .output()
        .with_context(|| format!("starting {}", app.display()))?;
    ensure!(
        version.status.success()
            && std::str::from_utf8(&version.stdout)?.trim_end() == format!("{NAME} {BUILD}"),
        "expected {NAME} {BUILD}, got {version:?}"
    );
    clap::check(&native("clap"), gui)?;
    vst::check(&native("vst3"), gui)?;
    #[cfg(target_os = "macos")]
    au::check(&native("component"), gui)?;
    Ok(())
}
