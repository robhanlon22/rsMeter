//! Exercise the portable editor dimensions, bad state and a host reset.
use super::{Instance, SESSION, id};
use anyhow::{Context, Result, ensure};
use lv2_sys::{
    LV2_ATOM__Chunk, LV2_Feature, LV2_STATE__interface, LV2_State_Interface, LV2_State_Status,
    LV2_State_Status_LV2_STATE_ERR_NO_FEATURE as NO_FEATURE,
};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};

unsafe extern "C" fn store(
    context: *mut c_void,
    key: u32,
    value: *const c_void,
    len: usize,
    ty: u32,
    flags: u32,
) -> LV2_State_Status {
    if key != id(SESSION.to_bytes_with_nul())
        || ty != id(LV2_ATOM__Chunk)
        || flags & 3 != 3
        || len != 12
        || value.is_null()
    {
        return 1;
    }
    // SAFETY: This test passes a live [u8;12], and the plugin provides len bytes.
    unsafe {
        value
            .cast::<u8>()
            .copy_to_nonoverlapping(context.cast(), len)
    };
    0
}

unsafe extern "C" fn get(
    context: *mut c_void,
    key: u32,
    len: *mut usize,
    ty: *mut u32,
    flags: *mut u32,
) -> *const c_void {
    if key != id(SESSION.to_bytes_with_nul()) || context.is_null() {
        return null();
    }
    // SAFETY: The plugin supplies writable out parameters for this property.
    unsafe {
        len.write(12);
        ty.write(id(LV2_ATOM__Chunk));
        flags.write(3);
    }
    context
}

fn size(width: u32, height: u32) -> [u8; 12] {
    let mut bytes = [0; 12];
    bytes[..4].copy_from_slice(b"RSM1");
    bytes[4..8].copy_from_slice(&height.to_le_bytes());
    bytes[8..].copy_from_slice(&width.to_le_bytes());
    bytes
}

pub(super) fn check(instance: &Instance<'_>, late_map: Option<&LV2_Feature>) -> Result<()> {
    // SAFETY: The loaded module owns the state interface. This instance and
    // every byte array passed as a callback context live throughout the call.
    unsafe {
        let extension = instance
            .descriptor
            .extension_data
            .context("LV2 extensions")?;
        let state = extension(LV2_STATE__interface.as_ptr().cast())
            .cast::<LV2_State_Interface>()
            .as_ref()
            .context("LV2 state")?;
        let save = state.save.context("save")?;
        let restore = state.restore.context("restore")?;
        let mut bytes = [0u8; 12];
        let handle = instance.handle;
        if late_map.is_some() {
            let data = bytes.as_mut_ptr().cast();
            ensure!(save(handle, Some(store), data, 0, null()) == NO_FEATURE);
            ensure!(restore(handle, Some(get), data, 0, null()) == NO_FEATURE);
        }
        let features = [late_map.map_or(null(), std::ptr::from_ref), null()];
        let read = |bytes: &mut [u8; 12]| {
            save(
                handle,
                Some(store),
                bytes.as_mut_ptr().cast(),
                0,
                features.as_ptr(),
            )
        };
        let load = |mut bytes: [u8; 12]| {
            restore(
                handle,
                Some(get),
                bytes.as_mut_ptr().cast(),
                0,
                features.as_ptr(),
            )
        };
        ensure!(read(&mut bytes) == 0 && bytes == size(1280, 720));
        ensure!(load(size(640, 360)) == 0);
        ensure!(load(size(0, 80)) != 0 && load([0; 12]) != 0);
        ensure!(read(&mut bytes) == 0 && bytes == size(640, 360));
        ensure!(restore(handle, Some(get), null_mut(), 0, features.as_ptr()) == 0);
        ensure!(read(&mut bytes) == 0 && bytes == size(1280, 720));
        ensure!(load(size(640, 360)) == 0);
    }
    Ok(())
}
