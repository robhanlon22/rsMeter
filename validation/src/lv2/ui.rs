//! Exercise the real X11 UI while the same instance observes the host's timeline.
use super::{Instance, URI, id};
use crate::{PLOT, editor_parent};
use anyhow::{Context, Result, ensure};
use lv2_sys::{
    LV2_ATOM__Float, LV2_ATOM__Long, LV2_ATOM__Object, LV2_ATOM__Sequence, LV2_Atom,
    LV2_Atom_Event, LV2_Atom_Event__bindgen_ty_1, LV2_Atom_Object_Body, LV2_Atom_Property_Body,
    LV2_Atom_Sequence, LV2_Atom_Sequence_Body, LV2_Feature, LV2_INSTANCE_ACCESS_URI,
    LV2_TIME__Position, LV2_TIME__frame, LV2_TIME__speed, LV2_UI__idleInterface, LV2_UI__parent,
    LV2_UI__resize, LV2UI_Descriptor, LV2UI_Handle, LV2UI_Idle_Interface, LV2UI_Resize,
};
use std::{
    ffi::{CStr, c_void},
    ptr::{null, null_mut},
};

// Construct the host's wire data from the LV2 C bindings. The last float
// needs four bytes of padding even on a 32-bit host.
#[repr(C, align(8))]
pub(super) struct Position {
    sequence: LV2_Atom_Sequence,
    event: LV2_Atom_Event,
    object: LV2_Atom_Object_Body,
    frame: LV2_Atom_Property_Body,
    sample: i64,
    speed: LV2_Atom_Property_Body,
    value: f32,
    pad: u32,
}

impl Position {
    fn new(value: f32) -> Self {
        let atom = |ty: &[u8], size| LV2_Atom {
            size,
            type_: id(ty),
        };
        Self {
            sequence: LV2_Atom_Sequence {
                atom: atom(LV2_ATOM__Sequence, 80),
                body: LV2_Atom_Sequence_Body { unit: 0, pad: 0 },
            },
            event: LV2_Atom_Event {
                time: LV2_Atom_Event__bindgen_ty_1 { frames: 0 },
                body: atom(LV2_ATOM__Object, 56),
            },
            object: LV2_Atom_Object_Body {
                id: 0,
                otype: id(LV2_TIME__Position),
            },
            frame: LV2_Atom_Property_Body {
                key: id(LV2_TIME__frame),
                context: 0,
                value: atom(LV2_ATOM__Long, 8),
            },
            sample: 44100,
            speed: LV2_Atom_Property_Body {
                key: id(LV2_TIME__speed),
                context: 0,
                value: atom(LV2_ATOM__Float, 4),
            },
            value,
            pad: 0,
        }
    }
}

const _: () = assert!(size_of::<Position>() == 88);

unsafe extern "C" fn request(handle: *mut c_void, width: i32, height: i32) -> i32 {
    // SAFETY: The host keeps this pair live through UI cleanup.
    unsafe { handle.cast::<[i32; 2]>().write([width, height]) };
    0
}

struct View<'a>(&'a LV2UI_Descriptor, LV2UI_Handle);
impl Drop for View<'_> {
    fn drop(&mut self) {
        // SAFETY: This is the only owner, and the instance and parent still exist.
        unsafe { self.0.cleanup.expect("UI cleanup")(self.1) };
    }
}

pub(super) fn check(instance: &Instance<'_>, ui: &LV2UI_Descriptor, path: &CStr) -> Result<()> {
    // SAFETY: The descriptors are live. Host features and the returned widget
    // are valid from open through cleanup, all on the same GUI thread.
    unsafe {
        let extension = ui.extension_data.context("UI extensions")?;
        let idle = extension(LV2_UI__idleInterface.as_ptr().cast())
            .cast::<LV2UI_Idle_Interface>()
            .as_ref()
            .and_then(|i| i.idle)
            .context("idle interface")?;
        let resize = extension(LV2_UI__resize.as_ptr().cast())
            .cast::<LV2UI_Resize>()
            .as_ref()
            .and_then(|i| i.ui_resize)
            .context("resize interface")?;
        let open = ui.instantiate.context("UI instantiate")?;
        let feature = |uri: &[u8], data| LV2_Feature {
            URI: uri.as_ptr().cast(),
            data,
        };
        let access = feature(LV2_INSTANCE_ACCESS_URI, instance.handle);
        for first in [true, false] {
            let mut window = editor_parent()?;
            let parent = feature(LV2_UI__parent, window.ptr());
            let mut requested = [0i32; 2];
            let mut sizes = LV2UI_Resize {
                handle: requested.as_mut_ptr().cast(),
                ui_resize: Some(request),
            };
            let size = feature(LV2_UI__resize, (&raw mut sizes).cast());
            let features = [
                &raw const parent,
                &raw const access,
                if first { &raw const size } else { null() },
                null(),
            ];
            let mut widget = null_mut();
            let handle = open(
                ui,
                URI.as_ptr(),
                path.as_ptr(),
                None,
                null_mut(),
                &raw mut widget,
                features.as_ptr(),
            );
            ensure!(!handle.is_null(), "X11 UI creation failed");
            let view = View(ui, handle);
            ensure!(!widget.is_null(), "X11 UI returned no widget");
            if first {
                ensure!(
                    requested == [640, 360],
                    "wrong initial X11 size {requested:?}"
                );
            } else {
                // Some hosts reopen without a resize callback and immediately
                // constrain the saved 1280×720 child, before the first idle.
                ensure!(resize(handle, -1, 200) != 0 && resize(handle, 0, 0) != 0);
                ensure!(resize(handle, 640, 360) == 0);
            }
            ensure!(idle(handle) == 0);
            window.verify_child()?;
            if first {
                crate::verify_controls(&window)?;
            }
            let before = window.plot(PLOT)?;
            if first {
                let header = (0, 0, 640, 39);
                let running = window.plot(header)?;
                instance.process(Some(&mut Position::new(0.)))?;
                window.verify_update(header, &running)?;
                ensure!(
                    window.plot(PLOT)? == before,
                    "stopped transport advanced LV2 measurements"
                );
            }
            instance.process(Some(&mut Position::new(-1.)))?;
            window.verify_update(PLOT, &before)?;
            if first {
                for (w, h) in [(320u16, 200u16), (1280, 720)] {
                    ensure!(resize(handle, w.into(), h.into()) == 0 && idle(handle) == 0);
                    window.resize_and_verify(w, h)?;
                }
            }
            drop(view);
            window.detached()?;
        }
    }
    Ok(())
}
