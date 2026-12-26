//! AUv3 stereo effect with an AppKit-hosted GPUI editor.
#![cfg(target_os = "macos")]
mod controller;
mod render;
mod unit;

use objc2::{ClassType, runtime::AnyClass};

/// Register the Objective-C principal class before Foundation reads the extension manifest.
pub fn register() -> &'static AnyClass {
    controller::Controller::class()
}
