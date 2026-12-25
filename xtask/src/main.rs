//! Repository checks and packaging without modifying plug-in search paths.
#![forbid(unsafe_code)]
#[cfg(target_os = "macos")]
mod macos;

use anyhow::{Context, Result, bail, ensure};
use rs_meter::NAME;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    App,
    Clap,
    Vst3,
    #[cfg(target_os = "macos")]
    Au,
}

impl Format {
    const ALL: &[Self] = &[
        Self::App,
        Self::Clap,
        Self::Vst3,
        #[cfg(target_os = "macos")]
        Self::Au,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Clap => "clap",
            Self::Vst3 => "vst3",
            #[cfg(target_os = "macos")]
            Self::Au => "au",
        }
    }

    fn binary(self) -> String {
        if self == Self::App {
            format!("{NAME}{}", env::consts::EXE_SUFFIX)
        } else {
            format!(
                "{}rs_meter_{}{}",
                env::consts::DLL_PREFIX,
                self.id(),
                env::consts::DLL_SUFFIX
            )
        }
    }
}

fn run(cmd: &mut Command) -> Result<()> {
    let result = cmd.status().with_context(|| format!("starting {cmd:?}"))?;
    ensure!(result.success(), "{cmd:?} exited with {result}");
    Ok(())
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

const USAGE: &str = "cargo xtask check [--format]
cargo xtask test
cargo xtask package [all|app|clap|vst3|au] [--debug]
cargo xtask verify [--gui]";

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("workspace root")?;
    env::set_current_dir(root)?;
    let mut args = env::args().skip(1);
    let task = args.next();
    let args: Vec<_> = args.collect();
    match task.as_deref() {
        None | Some("--help" | "-h") => {
            println!("{USAGE}");
            Ok(())
        }
        Some("check") if args.is_empty() || args == ["--format"] => {
            let mut fmt = cargo();
            fmt.args(["fmt", "--all"]);
            if args.is_empty() {
                fmt.arg("--check");
            }
            run(&mut fmt)?;
            run(cargo().args([
                "clippy",
                "--locked",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--",
                "-D",
                "warnings",
            ]))
        }
        Some("test") if args.is_empty() => test(root),
        Some("package") => package(root, args),
        Some("verify") if args.is_empty() || args == ["--gui"] => run(cargo()
            .args(["run", "--locked", "-p", "rs-meter-validation", "--"])
            .args(args)),
        _ => bail!("{USAGE}"),
    }
}

fn test(root: &Path) -> Result<()> {
    let mut tests = cargo();
    tests.args(["test", "--locked", "--workspace", "--all-features"]);
    if !cfg!(windows) {
        run(Command::new("python3").args([
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            ".agents/skills/airwindows-meter-sync/scripts",
        ]))?;
        let scratch = root.join("target");
        fs::create_dir_all(&scratch)?;
        let reference = scratch.join("meter-upstream.csv");
        run(Command::new("python3")
            .args(["-B", "validation/reference.py", "--output"])
            .arg(&reference))?;
        tests.env("RSMETER_REFERENCE", reference);
    }
    run(&mut tests)
}

fn package(root: &Path, args: Vec<String>) -> Result<()> {
    let mut debug = false;
    let mut selected = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--debug" => debug = true,
            "all" => selected = Format::ALL.to_vec(),
            _ => {
                let Some(format) = Format::ALL.iter().find(|format| arg == format.id()) else {
                    bail!("unknown or unavailable format {arg}. {USAGE}");
                };
                if !selected.contains(format) {
                    selected.push(*format);
                }
            }
        }
    }
    if selected.is_empty() {
        selected.extend(Format::ALL);
    }
    let target = env::current_exe()?
        .parent()
        .and_then(Path::parent)
        .context("target directory")?
        .join(if debug { "debug" } else { "release" });
    let dist = root.join(if debug { "dist/debug" } else { "dist" });
    let mut build = cargo();
    build.args(["build", "--locked"]);
    if !debug {
        build.arg("--release");
    }
    for format in &selected {
        build.arg("-p").arg(format!("rs-meter-{}", format.id()));
    }
    #[cfg(target_os = "macos")]
    if selected.contains(&Format::App) {
        build.args(["-p", "rs-meter-auv3"]);
    }
    run(&mut build)?;
    fs::create_dir_all(&dist)?;
    for format in selected {
        let file = target.join(format.binary());
        #[cfg(target_os = "macos")]
        let artifact = macos::bundle(&file, &dist, format)?;
        #[cfg(not(target_os = "macos"))]
        let artifact = portable(&file, &dist, format)?;
        println!("{}", artifact.display());
    }
    copy(&root.join("INSTALL.txt"), dist.join("INSTALL.txt"))?;
    notices(&dist)
}

fn notices(dest: &Path) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for name in ["LICENSE", "THIRD_PARTY.md", "DEPENDENCIES.txt"] {
        copy(&root.join(name), dest.join(name))?;
    }
    Ok(())
}

fn copy(source: &Path, path: PathBuf) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    ensure!(
        !path.is_symlink(),
        "refusing to replace a symlink at {}",
        path.display()
    );
    fs::copy(source, &path)
        .with_context(|| format!("copying {} to {}", source.display(), path.display()))?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn portable(file: &Path, dist: &Path, format: Format) -> Result<PathBuf> {
    let target = match format {
        Format::App => dist.join(format.binary()),
        Format::Clap => dist.join(format!("{NAME}.clap")),
        Format::Vst3 => {
            let arch = match env::consts::ARCH {
                "aarch64" if cfg!(windows) => "arm64",
                "arm64ec" if cfg!(windows) => "arm64ec",
                "aarch64" => "aarch64",
                "x86_64" => "x86_64",
                other => bail!("unsupported VST3 architecture {other}"),
            };
            let (system, ext) = if cfg!(windows) {
                ("win", "vst3")
            } else {
                ("linux", "so")
            };
            dist.join(format!("{NAME}.vst3/Contents/{arch}-{system}/{NAME}.{ext}"))
        }
    };
    copy(file, target.clone())?;
    Ok(target)
}
