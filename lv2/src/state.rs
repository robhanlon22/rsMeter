//! Save the same portable editor dimensions as the other hosts. The analyzer,
//! retained windows and transport override never enter a project file.
use crate::{SESSION, plugin::Plugin};
use airwindows_lv2_core::map;
use lv2_sys::{
    LV2_ATOM__Chunk, LV2_Feature, LV2_Handle, LV2_STATE__interface, LV2_State_Flags,
    LV2_State_Handle, LV2_State_Interface, LV2_State_Retrieve_Function, LV2_State_Status as Status,
    LV2_State_Status_LV2_STATE_ERR_BAD_TYPE as BAD_TYPE,
    LV2_State_Status_LV2_STATE_ERR_NO_FEATURE as NO_FEATURE,
    LV2_State_Status_LV2_STATE_ERR_UNKNOWN as ERROR, LV2_State_Status_LV2_STATE_SUCCESS as OK,
    LV2_State_Store_Function,
};
use rs_meter_editor::{EditorSize, STATE_SIZE};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr::null,
    slice,
};

/// The host can provide its map at instantiation or only for a state call.
pub(super) unsafe fn keys(features: *const *const LV2_Feature) -> Option<(u32, u32)> {
    let chunk = CStr::from_bytes_with_nul(LV2_ATOM__Chunk).ok()?;
    // SAFETY: The caller borrows features and their payloads for this call.
    unsafe { Some((map(features, SESSION)?, map(features, chunk)?)) }
}

unsafe extern "C" fn save(
    handle: LV2_Handle,
    store: LV2_State_Store_Function,
    data: LV2_State_Handle,
    _: u32,
    features: *const *const LV2_Feature,
) -> Status {
    // SAFETY: Save may overlap run. It reads only the live session's atomics.
    let (Some(p), Some(store)) = (unsafe { handle.cast::<Plugin>().as_ref() }, store) else {
        return ERROR;
    };
    // SAFETY: The host lends its optional state features through save.
    let Some((key, chunk)) = p.state.or_else(|| unsafe { keys(features) }) else {
        return NO_FEATURE;
    };
    let bytes = p.session.state();
    let flags = LV2_State_Flags::LV2_STATE_IS_POD | LV2_State_Flags::LV2_STATE_IS_PORTABLE;
    // SAFETY: The store callback copies the little-endian state before returning.
    unsafe {
        store(
            data,
            key,
            bytes.as_ptr().cast(),
            bytes.len(),
            chunk,
            flags.into(),
        )
    }
}

unsafe extern "C" fn restore(
    handle: LV2_Handle,
    get: LV2_State_Retrieve_Function,
    data: LV2_State_Handle,
    _: u32,
    features: *const *const LV2_Feature,
) -> Status {
    // SAFETY: Restore is called on a live instance using the host's state handle.
    let (Some(p), Some(get)) = (unsafe { handle.cast::<Plugin>().as_ref() }, get) else {
        return ERROR;
    };
    // SAFETY: The host lends its optional state features through restore.
    let Some((key, chunk)) = p.state.or_else(|| unsafe { keys(features) }) else {
        return NO_FEATURE;
    };
    let (mut len, mut ty, mut flags) = (0, 0, 0);
    // SAFETY: These three out-parameters are valid through the call.
    let raw = unsafe { get(data, key, &raw mut len, &raw mut ty, &raw mut flags) };
    if raw.is_null() {
        p.session.set_size(EditorSize::default());
        return OK;
    }
    if len != STATE_SIZE || ty != chunk {
        return BAD_TYPE;
    }
    // SAFETY: The host lends the declared bytes until restore returns.
    let bytes = unsafe { slice::from_raw_parts(raw.cast(), len) };
    if p.session.restore(bytes).is_some() {
        OK
    } else {
        BAD_TYPE
    }
}

static STATE: LV2_State_Interface = LV2_State_Interface {
    save: Some(save),
    restore: Some(restore),
};

pub(super) unsafe extern "C" fn extension(uri: *const c_char) -> *const c_void {
    // SAFETY: A non-null extension query is a NUL-terminated URI.
    if !uri.is_null() && unsafe { CStr::from_ptr(uri) }.to_bytes_with_nul() == LV2_STATE__interface
    {
        (&raw const STATE).cast()
    } else {
        null()
    }
}
