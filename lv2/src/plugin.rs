//! Instance ownership and the LV2 audio descriptor. Transport URIs are mapped
//! before playback. UI and state calls use only the shared editor session.
use crate::{URI, audio::Audio, state, timeline::Ids};
use airwindows_lv2_core::map;
use atomic_refcell::AtomicRefCell;
use lv2_sys::{
    LV2_ATOM__Float, LV2_ATOM__Long, LV2_ATOM__Object, LV2_ATOM__Sequence, LV2_ATOM__frameTime,
    LV2_Descriptor, LV2_Feature, LV2_Handle, LV2_TIME__Position, LV2_TIME__frame, LV2_TIME__speed,
};
use rs_meter_editor::Session;
use std::{
    ffi::{CStr, c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::{null, null_mut},
};

pub(super) struct Plugin {
    pub(super) session: Session,
    pub(super) state: Option<(u32, u32)>,
    audio: AtomicRefCell<Audio>,
    time: Option<Ids>,
}

fn time_ids(id: impl Fn(&[u8]) -> Option<u32>) -> Option<Ids> {
    Some(Ids {
        sequence: id(LV2_ATOM__Sequence)?,
        object: id(LV2_ATOM__Object)?,
        position: id(LV2_TIME__Position)?,
        speed: id(LV2_TIME__speed)?,
        frame: id(LV2_TIME__frame)?,
        float: id(LV2_ATOM__Float)?,
        long: id(LV2_ATOM__Long)?,
        frame_time: id(LV2_ATOM__frameTime)?,
    })
}

unsafe extern "C" fn instantiate(
    _: *const LV2_Descriptor,
    rate: f64,
    _: *const c_char,
    features: *const *const LV2_Feature,
) -> LV2_Handle {
    catch_unwind(|| {
        let audio = Audio::new(rate)?;
        let id = |uri: &[u8]| {
            // SAFETY: The host lends the feature list and its URID map for this call.
            unsafe { map(features, CStr::from_bytes_with_nul(uri).ok()?) }
        };
        // An audio-only host needs neither a transport clock nor state keys.
        let plugin = Plugin {
            session: Session::new(audio.meter.monitor()),
            // SAFETY: This is the same live feature list as above.
            state: unsafe { state::keys(features) },
            audio: AtomicRefCell::new(audio),
            time: time_ids(id),
        };
        Some(Box::into_raw(Box::new(plugin)).cast())
    })
    .ok()
    .flatten()
    .unwrap_or(null_mut())
}

unsafe extern "C" fn connect(handle: LV2_Handle, index: u32, port: *mut c_void) {
    // SAFETY: The host owns the instance from instantiate until cleanup.
    if let Some(p) = unsafe { handle.cast::<Plugin>().as_ref() }
        && let Ok(mut audio) = p.audio.try_borrow_mut()
        && let Some(slot) = audio.ports.get_mut(index as usize)
    {
        *slot = port;
    }
}

unsafe extern "C" fn activate(handle: LV2_Handle) {
    // SAFETY: The host keeps the instance alive across activation.
    if let Some(p) = unsafe { handle.cast::<Plugin>().as_ref() }
        && let Ok(mut audio) = p.audio.try_borrow_mut()
    {
        audio.reset();
    }
}

unsafe extern "C" fn run(handle: LV2_Handle, frames: u32) {
    // SAFETY: The host keeps the instance alive throughout this process call.
    if let Some(p) = unsafe { handle.cast::<Plugin>().as_ref() }
        && let Ok(mut audio) = p.audio.try_borrow_mut()
    {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: All connected ports are valid for this run. The audio
            // borrow serializes port access without locking out UI or state.
            unsafe { audio.run(frames as usize, p.time) };
        }));
    }
}

unsafe extern "C" fn cleanup(handle: LV2_Handle) {
    if !handle.is_null() {
        // SAFETY: The host returns the allocation once after releasing all users.
        unsafe { drop(Box::from_raw(handle.cast::<Plugin>())) };
    }
}

struct Descriptor(LV2_Descriptor);
// SAFETY: Every member is a static URI or a function pointer.
unsafe impl Sync for Descriptor {}

static DESCRIPTOR: Descriptor = Descriptor(LV2_Descriptor {
    URI: URI.as_ptr(),
    instantiate: Some(instantiate),
    connect_port: Some(connect),
    activate: Some(activate),
    run: Some(run),
    deactivate: None,
    cleanup: Some(cleanup),
    extension_data: Some(state::extension),
});

#[unsafe(no_mangle)]
extern "C" fn lv2_descriptor(index: u32) -> *const LV2_Descriptor {
    if index == 0 { &DESCRIPTOR.0 } else { null() }
}
