//! Meter's X11 UI has no writable parameters. A cloned session reads the
//! instance's retained audio history independently of the processing callback.
use crate::{UI, URI, plugin::Plugin};
use airwindows_lv2_core::{instance, ui};
use lv2_sys::{
    LV2_Feature, LV2UI_Controller, LV2UI_Descriptor, LV2UI_Handle, LV2UI_Widget,
    LV2UI_Write_Function,
};
use rs_meter_editor::{Editor, EditorSize};
use std::{
    ffi::{CStr, c_char},
    panic::catch_unwind,
    ptr::{null, null_mut},
};

struct View(Editor);

impl ui::Editor for View {
    fn show(&self) -> bool {
        self.0.show()
    }

    fn poll(&self) {
        // Baseview drives Meter's 33 ms tick on the X11 event thread.
    }

    fn resize(&self, width: u32, height: u32) -> bool {
        self.0.resize(EditorSize { width, height })
    }
}

unsafe extern "C" fn open(
    _: *const LV2UI_Descriptor,
    plugin_uri: *const c_char,
    _: *const c_char,
    _: LV2UI_Write_Function,
    _: LV2UI_Controller,
    out: *mut LV2UI_Widget,
    features: *const *const LV2_Feature,
) -> LV2UI_Handle {
    catch_unwind(|| {
        // SAFETY: The host supplies a NUL-terminated plug-in URI.
        if plugin_uri.is_null() || unsafe { CStr::from_ptr(plugin_uri) } != URI {
            return None;
        }
        // SAFETY: instance-access is the live LV2_Handle for the matched URI.
        let plugin = unsafe { instance::<Plugin>(features) }?;
        let size = plugin.session.size();
        // SAFETY: The host lends typed feature payloads and a widget output slot.
        // The shared wrapper retains the X11 parent until it drops this editor.
        unsafe {
            ui::open(features, out, size.width, size.height, |parent, _| {
                Some(View(Editor::attach(&plugin.session, parent).ok()?))
            })
        }
    })
    .ok()
    .flatten()
    .unwrap_or(null_mut())
}

struct Descriptor(LV2UI_Descriptor);
// SAFETY: Only immutable program-lifetime symbols are exposed by this descriptor.
unsafe impl Sync for Descriptor {}

static DESCRIPTOR: Descriptor = Descriptor(LV2UI_Descriptor {
    URI: UI.as_ptr(),
    instantiate: Some(open),
    cleanup: Some(ui::close::<View>),
    port_event: None,
    extension_data: Some(ui::extension::<View>),
});

#[unsafe(no_mangle)]
extern "C" fn lv2ui_descriptor(index: u32) -> *const LV2UI_Descriptor {
    if index == 0 { &DESCRIPTOR.0 } else { null() }
}
