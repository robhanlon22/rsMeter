//! Repository checks and packaging without modifying plug-in search paths.
#![forbid(unsafe_code)]
#[cfg(target_os = "linux")]
mod lv2;
#[cfg(target_os = "macos")]
mod macos;

use airwindows_packaging::{
    archive,
    desktop::{self, distribution},
    rack::Rack,
};
use anyhow::{Context, Result, bail, ensure};
use rs_meter::NAME;
use std::{env, fs, path::Path, process::Command};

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
cargo xtask package [all|app|clap|vst3|au|lv2] [--debug] [--i686]
cargo xtask verify [--debug] [--gui] [--i686] [--lv2-info]
cargo xtask archive [--i686]
RACK_DIR=/path/to/Rack-SDK cargo xtask package rack
RACK_DIR=/path/to/Rack-SDK cargo xtask verify rack
cargo xtask release [--stamp|--publish]";

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("workspace root")?;
    env::set_current_dir(root)?;
    let mut args = env::args().skip(1);
    let task = args.next();
    let mut args: Vec<_> = args.collect();
    let target = desktop::target(task.as_deref(), &mut args);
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
        Some("release") => Ok(airwindows_build::Release::parse(&args)?.run(NAME)?),
        Some(command @ ("package" | "verify")) if args == ["rack"] && !target.is_i686() => {
            let version = env!("CARGO_PKG_VERSION_MAJOR");
            Rack {
                name: NAME,
                package: "rs-meter-rack",
                version,
                manifest: &include_str!("../../rack/plugin.json.in").replace("@RELEASE@", version),
            }
            .run(root, command == "verify")?;
            Ok(())
        }
        Some("package") => Ok(desktop::package(
            root,
            target,
            &args,
            NAME,
            "rs-meter",
            #[cfg(target_os = "macos")]
            macos::PRODUCT,
        )?),
        Some("verify") => {
            let mut check = desktop::verification(root, target, "rs-meter-validation", &args)?;
            #[cfg(target_os = "linux")]
            if let Some(dist) = check.lv2 {
                lv2::verify(&dist)?;
            }
            run(&mut check.host)
        }
        Some("archive") if args.is_empty() => {
            let zip = archive::desktop(
                &distribution(root, target, false),
                NAME,
                env!("CARGO_PKG_VERSION_MAJOR"),
                target,
                false,
            )?;
            println!("{}", zip.display());
            Ok(())
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn i686_stages_only_compatible_plugins_in_a_separate_directory() {
        use airwindows_packaging::{
            Target,
            desktop::{Format, formats},
        };

        let abi = Target::I686;
        let expected = vec![
            Format::Clap,
            Format::Vst3,
            #[cfg(target_os = "linux")]
            Format::Lv2,
        ];
        assert_eq!(formats(abi, &[]).expect("default"), expected);
        assert_eq!(
            formats(abi, &["all".into(), "--debug".into()]).expect("all"),
            expected
        );
        assert!(formats(abi, &["app".into()]).is_err());
        assert_eq!(
            distribution(Path::new("."), abi, false),
            Path::new("./dist/i686")
        );
        assert_eq!(
            distribution(Path::new("."), abi, true),
            Path::new("./dist/debug/i686")
        );
    }

    #[test]
    fn workspace_and_install_guide_use_the_same_release_number() {
        let number = env!("CARGO_PKG_VERSION_MAJOR");
        assert_eq!(env!("CARGO_PKG_VERSION"), format!("{number}.0.0"));
        let heading = format!("{NAME} {number}");
        let underline = "=".repeat(heading.len());
        let mut lines = include_str!("../../INSTALL.txt").lines();
        assert_eq!(lines.next(), Some(heading.as_str()));
        assert_eq!(lines.next(), Some(underline.as_str()));
    }
}
