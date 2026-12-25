//! Apple bundle metadata and ad-hoc signing for local builds.
use super::{Format, copy, notices, run};
use anyhow::{Context, Result, ensure};
use rs_meter::{AU_MANUFACTURER, AU_SUBTYPE, AU_VERSION, AUV3_SUBTYPE, NAME, VENDOR};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

pub(super) fn bundle(source: &Path, out: &Path, format: Format) -> Result<PathBuf> {
    let extension = if format == Format::Au {
        "component"
    } else {
        format.id()
    };
    let path = out.join(format!("{NAME}.{extension}"));
    ensure!(
        !path.is_symlink(),
        "refusing to replace a symlink at {}",
        path.display()
    );
    let contents = path.join("Contents");
    let resources = contents.join("Resources");
    copy(source, contents.join("MacOS").join(NAME))?;
    notices(&resources)?;
    let (kind, extra) = match format {
        Format::App => {
            fs::write(resources.join("rsMeter.icns"), icon()?)?;
            app_extension(&source.with_file_name("rsMeterAUv3"), &contents)?;
            ("APPL",r"
    <key>CFBundleIconFile</key><string>rsMeter.icns</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>rsMeter analyzes your selected audio input when you choose Start input.</string>".to_owned())
        }
        Format::Au => ("BNDL", audio_component(AU_SUBTYPE, "rsMeterFactory")),
        Format::Clap | Format::Vst3 => ("BNDL", String::new()),
    };
    sign(&path, &metadata(NAME, format.id(), kind, &extra), None)?;
    Ok(path)
}

fn app_extension(source: &Path, contents: &Path) -> Result<()> {
    let path = contents.join("PlugIns/rsMeterAUv3.appex");
    copy(source, path.join("Contents/MacOS/rsMeterAUv3"))?;
    let controller = "RSMeterViewController";
    let component = audio_component(AUV3_SUBTYPE, controller);
    let extension = format!(
        r"
    <key>NSExtension</key>
    <dict>
        <key>NSExtensionPointIdentifier</key><string>com.apple.AudioUnit-UI</string>
        <key>NSExtensionPrincipalClass</key><string>{controller}</string>
        <key>NSExtensionAttributes</key>
        <dict>{component}
        </dict>
    </dict>"
    );
    let entitlements = Path::new(env!("CARGO_MANIFEST_DIR")).join("../auv3/rsMeter.entitlements");
    sign(
        &path,
        &metadata("rsMeterAUv3", "app.auv3", "XPC!", &extension),
        Some(&entitlements),
    )
}

fn sign(path: &Path, metadata: &str, entitlements: Option<&Path>) -> Result<()> {
    let plist = path.join("Contents/Info.plist");
    fs::write(&plist, metadata)?;
    run(Command::new("plutil").arg("-lint").arg(&plist))?;
    let mut sign = Command::new("codesign");
    sign.args(["--force", "--sign", "-", "--timestamp=none"]);
    if let Some(file) = entitlements {
        sign.arg("--entitlements").arg(file);
    }
    run(sign.arg(path))?;
    run(Command::new("codesign")
        .args(["--verify", "--strict", "--deep"])
        .arg(path))
}

fn audio_component(subtype: &str, factory: &str) -> String {
    format!(
        r"
    <key>AudioComponents</key>
    <array><dict>
        <key>type</key><string>aufx</string>
        <key>manufacturer</key><string>{AU_MANUFACTURER}</string>
        <key>subtype</key><string>{subtype}</string>
        <key>description</key><string>{NAME}</string>
        <key>name</key><string>{VENDOR}: {NAME}</string>
        <key>version</key><integer>{AU_VERSION}</integer>
        <key>factoryFunction</key><string>{factory}</string>
        <key>sandboxSafe</key><true/>
        <key>tags</key><array><string>Effects</string></array>
    </dict></array>"
    )
}

fn metadata(name: &str, id: &str, kind: &str, extra: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleName</key><string>{name}</string>
    <key>CFBundleExecutable</key><string>{name}</string>
    <key>CFBundleIdentifier</key><string>com.github.robhanlon22.rsMeter.{id}</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundlePackageType</key><string>{kind}</string>
    <key>CFBundleShortVersionString</key><string>{version}</string>
    <key>CFBundleVersion</key><string>3</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>{extra}
</dict>
</plist>
"#
    )
}

// Reuse the editor's three strokes on the Dock. Each native size gets its own render.
fn icon() -> Result<Vec<u8>> {
    let mut bytes = b"icns\0\0\0\0".to_vec();
    for (code, size) in [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
    ] {
        let mut pixels = Pixmap::new(size, size).context("allocating app icon")?;
        let scale = size as f32 / 64.;
        let mut paint = Paint::default();
        paint.set_color_rgba8(27, 31, 33, 255);
        let mut bg = PathBuilder::new();
        bg.move_to(18., 6.);
        bg.line_to(46., 6.);
        bg.cubic_to(54., 6., 58., 10., 58., 18.);
        bg.line_to(58., 46.);
        bg.cubic_to(58., 54., 54., 58., 46., 58.);
        bg.line_to(18., 58.);
        bg.cubic_to(10., 58., 6., 54., 6., 46.);
        bg.line_to(6., 18.);
        bg.cubic_to(6., 10., 10., 6., 18., 6.);
        bg.close();
        let transform = Transform::from_scale(scale, scale);
        pixels.fill_path(
            &bg.finish().context("icon face")?,
            &paint,
            FillRule::Winding,
            transform,
            None,
        );
        let mut strokes = PathBuilder::new();
        for x in [15.5, 24.5, 33.5] {
            strokes.move_to(x, 41.5);
            strokes.line_to(x + 10., 22.5);
            strokes.line_to(x + 15., 22.5);
            strokes.line_to(x + 5., 41.5);
            strokes.close();
        }
        paint.set_color_rgba8(255, 144, 61, 255);
        pixels.fill_path(
            &strokes.finish().context("icon mark")?,
            &paint,
            FillRule::Winding,
            transform,
            None,
        );
        let png = pixels.encode_png()?;
        bytes.extend(code);
        bytes.extend(((png.len() + 8) as u32).to_be_bytes());
        bytes.extend(png);
    }
    let len = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&len.to_be_bytes());
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_and_audio_component_versions_match_the_release() {
        // Advance the Mac build number for every release, including patches.
        let (release, build) = ("0.3.0", "3");
        assert_eq!(release, env!("CARGO_PKG_VERSION"));
        assert!(include_str!("../../INSTALL.txt").starts_with(&format!("{NAME} {release}\n")));
        let [hi, lo, minor, patch] = AU_VERSION.to_be_bytes();
        let major = u16::from_be_bytes([hi, lo]);
        assert_eq!(format!("{major}.{minor}.{patch}"), release);
        let component = audio_component(AU_SUBTYPE, "rsMeterFactory");
        let plist = metadata(NAME, "au", "BNDL", &component);
        assert!(plist.contains(&format!(
            "<key>version</key><integer>{AU_VERSION}</integer>"
        )));
        assert!(plist.contains(&format!(
            "<key>CFBundleShortVersionString</key><string>{release}</string>"
        )));
        assert!(plist.contains(&format!(
            "<key>CFBundleVersion</key><string>{build}</string>"
        )));
    }
}
