//! Private to the Rack binary. Audio and the UI never borrow the same handle.
use super::{Audio, Frame, Paper, Screen};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[repr(C)]
#[derive(Default)]
struct Handles {
    audio: *mut Audio,
    screen: *mut Screen,
}

#[unsafe(no_mangle)]
extern "C" fn rsm_new() -> Handles {
    catch_unwind(|| {
        let audio = Box::<Audio>::default();
        let screen = Box::new(Screen::new(audio.meter.monitor()));
        Handles {
            audio: Box::into_raw(audio),
            screen: Box::into_raw(screen),
        }
    })
    .unwrap_or_default()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rsm_free(handles: Handles) {
    if !handles.audio.is_null() {
        // SAFETY: rsm_new always creates the pair together. Rack's destructor
        // releases both exactly once after the last engine and UI callbacks.
        unsafe {
            drop(Box::from_raw(handles.audio));
            drop(Box::from_raw(handles.screen));
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rsm_sample(
    audio: *mut Audio,
    rate: f32,
    left: f32,
    right: f32,
    connected: bool,
    hold: bool,
    reset: bool,
) {
    // SAFETY: The Rack engine serializes process() on this module. No UI
    // callback receives this allocation, and the module owns it throughout.
    if let Some(audio) = unsafe { audio.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            audio.sample(rate, connected.then_some([left, right]), hold, reset);
        }));
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rsm_frame(screen: *mut Screen, width: f32, height: f32, dark: bool) -> Frame {
    let paper = if dark { Paper::Dark } else { Paper::Light };
    // SAFETY: Only the display thread calls this function, between paints.
    // The returned pointer is borrowed until the next call or destruction.
    let screen = unsafe { screen.as_mut() };
    screen
        .and_then(|s| catch_unwind(AssertUnwindSafe(|| s.frame(width, height, paper))).ok())
        .unwrap_or(Frame {
            score: -1,
            ..Frame::default()
        })
}
