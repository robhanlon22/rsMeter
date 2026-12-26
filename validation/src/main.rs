//! Smoke tests for trusted, locally packaged rsMeter binaries. No audio device or DAW.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Exercise the AUv2 C ABI")]
mod au;
#[expect(
    unsafe_code,
    reason = "Load the test CLAP library and lend a native window"
)]
mod clap;
#[cfg(target_os = "linux")]
#[expect(
    unsafe_code,
    reason = "Load the packaged LV2 binary through the public C ABI"
)]
mod lv2;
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

const EDITOR: (u16, u16) = (640, 360);

fn editor_parent() -> Result<Window> {
    Window::new(EDITOR.0, EDITOR.1)
}

// Restore the original size so the next open can use the same parent.
const RESIZES: [(u16, u16); 2] = [(512, 288), EDITOR];

// Exclude the changing rate label. This must detect both the first reading at
// 44.1 kHz and the cleared plot before a full window has elapsed at 192 kHz.
#[cfg(target_os = "linux")]
const PLOT: (i16, i16, u16, u16) = (98, 40, 542, 320);

// Use real pointer events only on CI's private virtual display. The header
// switches between a white Hold label and an orange Resume label. A hover
// repaint alone must not count as a successful press.
#[cfg(target_os = "linux")]
fn verify_controls(window: &Window) -> Result<()> {
    use std::time::{Duration, Instant};

    if std::env::var("RSAIRWINDOWS_XVFB_DRAG").as_deref() != Ok("1") {
        return Ok(());
    }
    for (control, point, held) in [
        ("Hold", (555, 20), true),
        ("Reset", (608, 20), false),
        ("plot", (330, 225), true),
        ("Resume", (548, 20), false),
    ] {
        window.click(point)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let label = window.plot((511, 0, 68, 39))?;
            let pixels = label.as_chunks::<4>().0.iter().filter(|&&[b, g, r, _]| {
                if held {
                    r > 185 && (75..185).contains(&g) && b < 112 && r - g > 43
                } else {
                    r.min(g).min(b) > 192
                }
            });
            if pixels.count() >= 10 {
                break;
            }
            ensure!(Instant::now() < deadline, "{control} did not toggle hold");
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut gui = false;
    let mut debug = false;
    let mut i686 = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--gui" => gui = true,
            "--debug" => debug = true,
            "--i686" => i686 = true,
            _ => anyhow::bail!("unknown verification option {arg}"),
        }
    }
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist");
    if debug {
        root.push("debug");
    }
    if i686 {
        ensure!(
            cfg!(all(target_arch = "x86", any(windows, target_os = "linux"))) && usize::BITS == 32,
            "--i686 requires a 32-bit x86 host process on Linux or Windows"
        );
        root.push("i686");
    }
    let root = root.canonicalize()?;
    println!(
        "Validating {NAME} {BUILD} on {} {} ({}-bit host)",
        std::env::consts::OS,
        std::env::consts::ARCH,
        usize::BITS
    );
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
            "x86" if cfg!(target_os = "linux") => "i686",
            arch => arch,
        };
        root.join(format!(
            "{NAME}.vst3/Contents/{arch}-{system}/{NAME}.{suffix}"
        ))
    };
    if !i686 {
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
    }
    // A Windows DAW can unload either editor DLL and load another in the
    // same process. A new process per format would hide stale callbacks.
    let clap = native("clap");
    let vst3 = native("vst3");
    let cycles = if cfg!(windows) && gui { 4 } else { 1 };
    for _ in 0..cycles {
        clap::check(&clap, gui)?;
        vst::check(&vst3, gui)?;
        #[cfg(windows)]
        for path in [&clap, &vst3] {
            let name = path.file_name().context("missing plug-in filename")?;
            ensure!(
                libloading::os::windows::Library::open_already_loaded(name).is_err(),
                "{} is still loaded",
                path.display()
            );
        }
    }
    #[cfg(target_os = "linux")]
    lv2::check(&root.join(format!("{NAME}.lv2")), gui)?;
    #[cfg(target_os = "macos")]
    au::check(&native("component"), gui)?;
    Ok(())
}
