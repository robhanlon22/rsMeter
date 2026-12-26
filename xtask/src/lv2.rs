//! Discover the staged bundle through Lilv, independently of the audio host.
use airwindows_packaging::lv2;
use anyhow::{Result, ensure};
use rs_meter::NAME;
use std::{fs, path::Path};

pub(super) fn verify(dist: &Path) -> Result<()> {
    const URI: &str = "https://github.com/robhanlon22/rsMeter#lv2";
    let bundle = dist.join(format!("{NAME}.lv2"));
    let entries = lv2::uris(&bundle)?;
    ensure!(entries == [URI], "unexpected LV2 entries {entries:?}");
    let info = lv2::info(&bundle, URI)?;
    check(&info, &fs::read_to_string(bundle.join("plugin.ttl"))?)?;
    println!("Lilv found {NAME}, stereo audio, optional transport, state and X11 UI.");
    Ok(())
}

fn check(info: &str, metadata: &str) -> Result<()> {
    for field in [
        "https://github.com/robhanlon22/rsMeter#x11",
        "ui#X11UI",
        "state#interface",
        "urid#map",
    ] {
        ensure!(info.contains(field), "missing LV2 feature {field}");
    }
    ensure!(
        info.matches("/rsMeter.lv2/rsMeter.so").count() == 2,
        "expected a single shared LV2 and X11 library"
    );
    let mut ports: Vec<Vec<&str>> = Vec::new();
    for line in info.lines().map(str::trim) {
        if let Some(index) = line.strip_prefix("Port ").and_then(|s| s.strip_suffix(':')) {
            ensure!(
                index.parse::<usize>()? == ports.len(),
                "unexpected LV2 port index {index}"
            );
            ports.push(Vec::new());
        } else if let Some(fields) = ports.last_mut() {
            fields.push(line);
        }
    }
    let symbols = ["input_l", "input_r", "output_l", "output_r", "time"];
    ensure!(
        ports.len() == symbols.len(),
        "expected four audio ports and one time port"
    );
    for (i, (fields, symbol)) in ports.iter().zip(symbols).enumerate() {
        let direction = if matches!(i, 2 | 3) {
            "#OutputPort"
        } else {
            "#InputPort"
        };
        let kind = if i == 4 { "#AtomPort" } else { "#AudioPort" };
        let has = |suffix| fields.iter().any(|line| line.ends_with(suffix));
        ensure!(
            has(direction)
                && has(kind)
                && fields.iter().any(|line| line
                    .strip_prefix("Symbol:")
                    .is_some_and(|v| v.trim() == symbol)),
            "wrong LV2 port {symbol}"
        );
        if i == 4 {
            ensure!(
                has("#connectionOptional"),
                "the meter must work without host time"
            );
        }
    }
    let number = env!("CARGO_PKG_VERSION_MAJOR");
    for field in [
        &format!("doap:revision \"{number}\""),
        "atom:Sequence",
        "time:Position",
        "lv2:optionalFeature urid:map",
        "lv2:AnalyserPlugin",
    ] {
        ensure!(metadata.contains(field), "missing {field} in plugin.ttl");
    }
    Ok(())
}
