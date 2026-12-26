//! A Linux LV2 host with no links to the processor or editor crates.
mod state;
mod ui;

use crate::{N, RATES, samples};
use anyhow::{Context, Result, ensure};
use libloading::Library;
use lv2_sys::{
    LV2_ATOM__Chunk, LV2_ATOM__Float, LV2_ATOM__Long, LV2_ATOM__Object, LV2_ATOM__Sequence,
    LV2_ATOM__frameTime, LV2_Descriptor, LV2_Feature, LV2_Handle, LV2_TIME__Position,
    LV2_TIME__frame, LV2_TIME__speed, LV2_URID__map, LV2_URID_Map, LV2UI_Descriptor,
};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};

const URI: &CStr = c"https://github.com/robhanlon22/rsMeter#lv2";
const UI: &CStr = c"https://github.com/robhanlon22/rsMeter#x11";
const SESSION: &CStr = c"https://github.com/robhanlon22/rsMeter#session";

fn id(uri: &[u8]) -> u32 {
    let uris: &[&[u8]] = &[
        SESSION.to_bytes_with_nul(),
        LV2_ATOM__Chunk,
        LV2_ATOM__Sequence,
        LV2_ATOM__frameTime,
        LV2_ATOM__Object,
        LV2_ATOM__Long,
        LV2_ATOM__Float,
        LV2_TIME__Position,
        LV2_TIME__speed,
        LV2_TIME__frame,
    ];
    uris.iter()
        .position(|v| *v == uri)
        .map_or(0, |i| i as u32 + 1)
}

unsafe extern "C" fn map(_: *mut c_void, uri: *const c_char) -> u32 {
    // SAFETY: The plugin supplies a live NUL-terminated URI during mapping.
    id(unsafe { CStr::from_ptr(uri) }.to_bytes_with_nul())
}

struct Instance<'a> {
    descriptor: &'a LV2_Descriptor,
    handle: LV2_Handle,
}

impl Drop for Instance<'_> {
    fn drop(&mut self) {
        // SAFETY: This runner owns the instance and has already closed any UI.
        unsafe { self.descriptor.cleanup.expect("LV2 cleanup")(self.handle) };
    }
}

impl Instance<'_> {
    // Lend the same source as separate, in-place and swapped output buffers.
    fn process(&self, time: Option<&mut ui::Position>) -> Result<()> {
        let connect = self.descriptor.connect_port.context("connect_port")?;
        let run = self.descriptor.run.context("run")?;
        let mut input = samples().map(|p| p.map(|x| x as f32));
        input[0][25] = f32::from_bits(0x7fc12345);
        let expected = input.map(|p| p.map(f32::to_bits));
        let mut output = [[0f32; N]; 2];
        let [l, r] = input.each_mut().map(|p| p.as_mut_ptr().cast());
        let [ol, or] = output.each_mut().map(|p| p.as_mut_ptr().cast());
        let events = time.map_or(null_mut(), |v| std::ptr::from_mut(v).cast());
        // SAFETY: All buffers live through the final run. Input and output
        // pointers alias only for LV2's explicitly supported in-place processing.
        unsafe {
            connect(self.handle, 0, l);
            connect(self.handle, 1, r);
            connect(self.handle, 4, events);
            for (a, b) in [(ol, or), (l, r), (r, l)] {
                connect(self.handle, 2, a);
                connect(self.handle, 3, b);
                run(self.handle, 0);
                run(self.handle, N as u32);
                if a == ol {
                    ensure!(
                        output.map(|p| p.map(f32::to_bits)) == expected,
                        "LV2 split output"
                    );
                } else if a == l {
                    ensure!(
                        input.map(|p| p.map(f32::to_bits)) == expected,
                        "LV2 in-place output"
                    );
                } else {
                    ensure!(
                        [input[1], input[0]].map(|p| p.map(f32::to_bits)) == expected,
                        "LV2 crossed output"
                    );
                }
            }
            for index in 0..5 {
                connect(self.handle, index, null_mut());
            }
        }
        Ok(())
    }
}

pub(super) fn check(bundle: &Path, gui: bool) -> Result<()> {
    let root = CString::new([bundle.as_os_str().as_bytes(), b"/"].concat())?;
    // SAFETY: Load only the workspace-built module. All descriptors, the map
    // feature and the bundle path outlive the instances using them.
    unsafe {
        let image = Library::new(bundle.join("rsMeter.so"))?;
        let descriptor =
            image.get::<unsafe extern "C" fn(u32) -> *const LV2_Descriptor>(b"lv2_descriptor")?;
        let ui = image
            .get::<unsafe extern "C" fn(u32) -> *const LV2UI_Descriptor>(b"lv2ui_descriptor")?;
        ensure!(descriptor(1).is_null() && ui(1).is_null());
        let desc = descriptor(0).as_ref().context("missing LV2 descriptor")?;
        let view = ui(0).as_ref().context("missing X11 descriptor")?;
        ensure!(CStr::from_ptr(desc.URI) == URI && CStr::from_ptr(view.URI) == UI);
        let mut mapper = LV2_URID_Map {
            handle: null_mut(),
            map: Some(map),
        };
        let map_feature = LV2_Feature {
            URI: LV2_URID__map.as_ptr().cast(),
            data: (&raw mut mapper).cast(),
        };
        let features = [&raw const map_feature, null()];
        let open = desc.instantiate.context("instantiate")?;
        ensure!(open(desc, f64::NAN, root.as_ptr(), features.as_ptr()).is_null());
        let activate = desc.activate.context("activate")?;
        {
            let handle = open(desc, 44100., root.as_ptr(), [null()].as_ptr());
            ensure!(!handle.is_null(), "audio-only LV2 host");
            let audio = Instance {
                descriptor: desc,
                handle,
            };
            activate(handle);
            state::check(&audio, Some(&map_feature))?;
            audio.process(None)?;
        }
        for &rate in RATES {
            let handle = open(desc, rate, root.as_ptr(), features.as_ptr());
            ensure!(!handle.is_null(), "LV2 instantiate at {rate}");
            let instance = Instance {
                descriptor: desc,
                handle,
            };
            activate(handle);
            state::check(&instance, None)?;
            if gui && rate == 44100. {
                ui::check(&instance, view, &root)?;
            }
            instance.process(None)?;
        }
    }
    println!(
        "LV2 passed at {} rates. State verified. Window checks {gui}",
        RATES.len()
    );
    Ok(())
}
