//! Linux LV2 stereo analyzer and identities shared with the bundle writer.
use std::ffi::CStr;

#[cfg(any(target_os = "linux", test))]
#[expect(unsafe_code, reason = "Host-owned LV2 audio and transport buffers")]
mod audio;
#[cfg(any(target_os = "linux", test))]
mod timeline;

/// Identity of the stereo analyzer.
pub const URI: &CStr = c"https://github.com/robhanlon22/rsMeter#lv2";
/// Embedded X11 editor.
pub const UI: &CStr = c"https://github.com/robhanlon22/rsMeter#x11";
/// Key for the portable editor-size state.
pub const SESSION: &CStr = c"https://github.com/robhanlon22/rsMeter#session";
/// Optional time:Position input, following the stereo inputs and outputs.
pub const TIME: usize = 4;

#[cfg(target_os = "linux")]
#[expect(
    unsafe_code,
    reason = "Export the LV2 descriptor and borrow host-managed ports"
)]
mod plugin;
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "Exchange portable state via LV2 host callbacks")]
mod state;
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "Borrow the LV2 instance and X11 editor parent")]
mod ui;
