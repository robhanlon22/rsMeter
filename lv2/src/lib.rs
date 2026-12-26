//! Linux LV2 stereo analyzer and its embedded X11 editor.
//!
//! The audio and UI descriptors share one library in the `rsMeter.lv2`
//! bundle. Ports 0 and 1 take the left and right inputs. Ports 2 and 3
//! return those samples unchanged. Each port carries one plane of `f32`
//! samples. The optional [`TIME`] port follows the host transport.
//!
//! A host can process audio without a UI or URI map. The X11 editor needs
//! a parent, idle callbacks, and access to the same plug-in instance.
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
/// URI of the portable editor-size record stored as an `atom:Chunk`.
/// The host can supply its URI map at instantiation or during save and restore.
pub const SESSION: &CStr = c"https://github.com/robhanlon22/rsMeter#session";
/// Port index for a frame-timed sequence of `time:Position` objects.
/// An empty sequence keeps the previous clock. Disconnecting the port
/// restores free running.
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
