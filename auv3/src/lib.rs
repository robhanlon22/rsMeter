//! AUv3 stereo effect with an AppKit-hosted GPUI editor.
#![cfg(target_os = "macos")]
mod controller;
mod render;
mod unit;

use objc2::{ClassType, rc::Retained, runtime::AnyClass};
use objc2_foundation::{NSError, NSString};

/// Register the Objective-C principal class before Foundation reads the extension manifest.
pub fn register() -> &'static AnyClass {
    controller::Controller::class()
}

#[expect(
    unsafe_code,
    reason = "Autorelease an NSError into a caller-owned slot"
)]
unsafe fn fail(slot: *mut *mut NSError, code: i32) {
    if !slot.is_null() {
        // SAFETY: The caller provided an NSError** output slot. Return a +0 error.
        unsafe {
            let error = NSError::errorWithDomain_code_userInfo(
                &NSString::from_str("NSOSStatusErrorDomain"),
                code as isize,
                None,
            );
            slot.write(Retained::autorelease_return(error));
        }
    }
}
