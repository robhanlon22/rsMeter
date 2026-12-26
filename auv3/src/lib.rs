//! Stereo Audio Unit extension embedded in the macOS app.
//!
//! The AppKit controller owns a shared editor session and can open a
//! view before the host requests its audio unit. The render block accepts
//! two planar `f32` channels and passes them through even during bypass.
#![cfg(target_os = "macos")]
mod controller;
mod render;
mod unit;

use objc2::{ClassType, runtime::AnyClass};

/// Register and return the `RSMeterViewController` principal class.
/// Call before extension startup so Foundation can resolve the name in
/// the embedded extension’s manifest.
pub fn register() -> &'static AnyClass {
    controller::Controller::class()
}
