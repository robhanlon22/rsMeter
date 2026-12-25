//! Give the AUv2 editor factory an Objective-C class entry in the component.
#![forbid(unsafe_code)]

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo::rerun-if-changed=src/factory.m");
    // No Rust symbol references the class. Link the object directly so the
    // linker keeps it without force-loading any other Objective-C archives.
    let objects = cc::Build::new()
        .file("src/factory.m")
        // Use the SDK's opaque AudioUnit pointer, matching objc2-audio-toolbox.
        .define("AUDIOCOMPONENT_NOCARBONINSTANCES", "1")
        .flag("-fobjc-arc")
        .compile_intermediates();
    for object in objects {
        println!("cargo::rustc-link-arg-cdylib={}", object.display());
    }
}
