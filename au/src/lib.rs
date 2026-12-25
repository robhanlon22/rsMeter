//! Native Audio Unit v2. Core Audio owns the stable allocation between Factory
//! and Close. Mutable render state always has a single non-blocking borrower.
//! The selector table and host callback handling follow rsAirwindows (MIT).
#![cfg(target_os = "macos")]

mod properties;
mod render;
mod setup;
mod state;
mod view;

use atomic_refcell::AtomicRefCell;
use objc2_audio_toolbox::{
    self as au, AudioComponentDescription, AudioComponentPlugInInterface, AudioUnit,
};
use rs_meter::{Meter, PROGRAM};
use rs_meter_editor::Session;
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed},
};

const TYPE: u32 = u32::from_be_bytes(*b"aufx");
const MANUFACTURER: u32 = u32::from_be_bytes(
    *rs_meter::AU_MANUFACTURER
        .as_bytes()
        .as_array()
        .expect("fourcc"),
);
const SUBTYPE: u32 =
    u32::from_be_bytes(*rs_meter::AU_SUBTYPE.as_bytes().as_array().expect("fourcc"));
const BUSY: i32 = au::kAudioUnitErr_CannotDoInCurrentContext;
type Status = Result<(), i32>;

// Core Audio erases the signatures of selectors in the dispatch table. On macOS
// function and data pointers have the same representation.
#[repr(C)]
struct Interface {
    open: extern "C" fn(&mut Plugin, AudioUnit) -> i32,
    close: extern "C" fn(Box<Plugin>) -> i32,
    lookup: extern "C" fn(i16) -> *const c_void,
    reserved: *mut c_void,
}

const _: () = assert!(size_of::<Interface>() == size_of::<AudioComponentPlugInInterface>());

#[repr(C)]
struct Plugin {
    interface: Interface,
    instance: AudioUnit,
    session: Session,
    preset_name: AtomicRefCell<String>,
    bypass: AtomicBool,
    setup: AtomicRefCell<setup::Setup>,
    engine: AtomicRefCell<render::Engine>,
    listeners: AtomicRefCell<Vec<properties::Listener>>,
    last_error: AtomicI32,
}

// SAFETY: This is the unique symbol named by the bundle's AudioComponents entry.
// The host supplies a live description and takes ownership of the interface.
#[expect(unsafe_code, reason = "Export the AU factory named by the bundle")]
#[unsafe(export_name = "rsMeterFactory")]
extern "C" fn factory(
    request: Option<&AudioComponentDescription>,
) -> *mut AudioComponentPlugInInterface {
    let Some(request) = request else {
        return null_mut();
    };
    if request.componentType != TYPE
        || request.componentSubType != SUBTYPE
        || request.componentManufacturer != MANUFACTURER
    {
        return null_mut();
    }
    // The interface is the first field of a repr(C) allocation.
    Box::into_raw(Box::new(Plugin::new())).cast()
}

impl Plugin {
    fn new() -> Self {
        let meter = Meter::default();
        Self {
            interface: Interface {
                open,
                close,
                lookup,
                reserved: null_mut(),
            },
            instance: null_mut(),
            session: Session::new(meter.monitor()),
            preset_name: AtomicRefCell::new(PROGRAM.to_owned()),
            bypass: AtomicBool::new(false),
            setup: AtomicRefCell::new(setup::Setup::default()),
            engine: AtomicRefCell::new(render::Engine {
                meter,
                buffers: None,
            }),
            listeners: AtomicRefCell::new(Vec::new()),
            last_error: AtomicI32::new(0),
        }
    }

    fn initialized(&self) -> Result<bool, i32> {
        Ok(self
            .engine
            .try_borrow()
            .map_err(|_| BUSY)?
            .buffers
            .is_some())
    }
}

extern "C" fn open(unit: &mut Plugin, instance: AudioUnit) -> i32 {
    unit.instance = instance;
    guard(|| view::register(instance, unit.session.clone()))
}

extern "C" fn close(unit: Box<Plugin>) -> i32 {
    guard(|| view::unregister(unit.instance))
}

extern "C" fn lookup(selector: i16) -> *const c_void {
    let Ok(selector) = u32::try_from(selector) else {
        return null();
    };
    match selector {
        au::kAudioUnitInitializeSelect => initialize as _,
        au::kAudioUnitUninitializeSelect => uninitialize as _,
        au::kAudioUnitResetSelect => reset as _,
        au::kAudioUnitGetParameterSelect => get_parameter as _,
        au::kAudioUnitSetParameterSelect => set_parameter as _,
        au::kAudioUnitGetPropertyInfoSelect => properties::info as _,
        au::kAudioUnitGetPropertySelect => properties::get as _,
        au::kAudioUnitSetPropertySelect => properties::set as _,
        au::kAudioUnitAddPropertyListenerSelect => properties::listen as _,
        au::kAudioUnitRemovePropertyListenerSelect => properties::remove as _,
        au::kAudioUnitRemovePropertyListenerWithUserDataSelect => properties::remove_exact as _,
        au::kAudioUnitAddRenderNotifySelect => setup::add_notify as _,
        au::kAudioUnitRemoveRenderNotifySelect => setup::remove_notify as _,
        au::kAudioUnitRenderSelect => render::render as _,
        au::kAudioUnitProcessSelect => render::process as _,
        _ => null(),
    }
}

fn catch_failure(task: impl FnOnce() -> Status) -> Status {
    catch_unwind(AssertUnwindSafe(task)).unwrap_or(Err(au::kAudioUnitErr_FailedInitialization))
}

fn guard(task: impl FnOnce() -> Status) -> i32 {
    catch_failure(task).err().unwrap_or(0)
}

extern "C" fn initialize(unit: &Plugin) -> i32 {
    guard(|| {
        let setup = unit.setup.try_borrow().map_err(|_| BUSY)?;
        let mut engine = unit.engine.try_borrow_mut().map_err(|_| BUSY)?;
        if engine.buffers.is_none() {
            engine.prepare(&setup)?;
        }
        Ok(())
    })
}

extern "C" fn uninitialize(unit: &Plugin) -> i32 {
    guard(|| {
        unit.engine.try_borrow_mut().map_err(|_| BUSY)?.buffers = None;
        Ok(())
    })
}

extern "C" fn reset(unit: &Plugin, scope: u32, elem: u32) -> i32 {
    guard(|| {
        if elem != 0 {
            return Err(au::kAudioUnitErr_InvalidElement);
        }
        if scope > au::kAudioUnitScope_Output {
            return Err(au::kAudioUnitErr_InvalidScope);
        }
        unit.engine.try_borrow_mut().map_err(|_| BUSY)?.reset();
        unit.last_error.store(0, Relaxed);
        Ok(())
    })
}

extern "C" fn get_parameter(_: &Plugin, _: u32, _: u32, _: u32, _: *mut f32) -> i32 {
    au::kAudioUnitErr_InvalidParameter
}

extern "C" fn set_parameter(_: &Plugin, _: u32, _: u32, _: u32, _: f32, _: u32) -> i32 {
    au::kAudioUnitErr_InvalidParameter
}
