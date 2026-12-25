//! VST3 single-component effect. A controller queried from the component can
//! create any number of views of its meter without messaging the render thread.
mod audio;
mod component;
mod view;

use component::Component;
use rs_meter::{KEY, NAME, VENDOR};
use std::{
    ffi::{c_char, c_void},
    ptr,
};
use vst3::Steinberg::int32;
use vst3::{
    Class, ComPtr, ComWrapper,
    Steinberg::{
        FIDString, FUnknown, IPluginFactory, IPluginFactory2, IPluginFactory2Trait,
        IPluginFactoryTrait, PClassInfo, PClassInfo_, PClassInfo2, PFactoryInfo, TUID,
        kInvalidArgument, kNoInterface, kResultOk, tresult,
    },
    com_scrape_types::{Guid, Unknown},
};

// The first eight bytes spell "rsAWproc". The SDK handles platform GUID endianness.
const CID: TUID = vst3::uid(0x7273_4157, 0x7072_6f63, (KEY >> 32) as u32, KEY as u32);

fn ascii<const N: usize>(s: &str) -> [c_char; N] {
    let mut out = [0; N];
    for (slot, b) in out.iter_mut().take(N.saturating_sub(1)).zip(s.bytes()) {
        *slot = b as c_char;
    }
    out
}

struct Factory;

impl Class for Factory {
    type Interfaces = (IPluginFactory2,);
}

fn info() -> PClassInfo {
    PClassInfo {
        cid: CID,
        category: ascii("Audio Module Class"),
        name: ascii(NAME),
        cardinality: PClassInfo_::ClassCardinality_::kManyInstances as int32,
    }
}

#[expect(unsafe_code, reason = "VST3 factory ABI and host-owned output slots")]
impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, output: *mut PFactoryInfo) -> tresult {
        if output.is_null() {
            return kInvalidArgument;
        }
        let factory = PFactoryInfo {
            vendor: ascii(VENDOR),
            url: ascii(env!("CARGO_PKG_REPOSITORY")),
            email: ascii(""),
            flags: 0,
        };
        // SAFETY: The host provides storage for one PFactoryInfo.
        unsafe { output.write(factory) };
        kResultOk
    }

    unsafe fn countClasses(&self) -> i32 {
        1
    }

    unsafe fn getClassInfo(&self, index: i32, output: *mut PClassInfo) -> tresult {
        if index != 0 || output.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: The host provides storage for one PClassInfo.
        unsafe { output.write(info()) };
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        class: FIDString,
        iid: FIDString,
        output: *mut *mut c_void,
    ) -> tresult {
        if output.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: Failure must leave the caller's result slot null.
        unsafe { output.write(ptr::null_mut()) };
        if class.is_null() || iid.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: VST3 passes two 16-byte IDs, despite the C string parameter types.
        let (class, interface) =
            unsafe { (class.cast::<TUID>().read(), iid.cast::<Guid>().read()) };
        if class != CID {
            return kNoInterface;
        }
        let Some(instance) = ComWrapper::new(Component::new()).to_com_ptr::<FUnknown>() else {
            return kNoInterface;
        };
        // SAFETY: The local COM reference keeps the component alive while querying.
        let Some(interface) = (unsafe { FUnknown::query_interface(instance.as_ptr(), &interface) })
        else {
            return kNoInterface;
        };
        // SAFETY: Transfer the queried interface's retained reference to the host.
        unsafe { output.write(interface) };
        kResultOk
    }
}

#[expect(unsafe_code, reason = "VST3 extended class descriptor ABI")]
impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: i32, output: *mut PClassInfo2) -> tresult {
        if index != 0 || output.is_null() {
            return kInvalidArgument;
        }
        let basic = info();
        let detail = PClassInfo2 {
            cid: basic.cid,
            cardinality: basic.cardinality,
            category: basic.category,
            name: basic.name,
            classFlags: 0,
            subCategories: ascii("Fx|Analyzer"),
            vendor: ascii(VENDOR),
            version: ascii(env!("CARGO_PKG_VERSION")),
            sdkVersion: ascii("VST 3.8.0"),
        };
        // SAFETY: The host provides storage for one PClassInfo2.
        unsafe { output.write(detail) };
        kResultOk
    }
}

// SAFETY: Exactly one set of ABI entry points per native module. Never retain handles.
#[expect(unsafe_code, reason = "SDK module entry symbol")]
#[cfg_attr(target_os = "macos", unsafe(export_name = "bundleEntry"))]
#[cfg_attr(target_os = "linux", unsafe(export_name = "ModuleEntry"))]
#[cfg_attr(windows, unsafe(export_name = "InitDll"))]
extern "system" fn enter(#[cfg(not(windows))] _handle: *mut c_void) -> bool {
    true
}

// SAFETY: Paired with the module entry above.
#[expect(unsafe_code, reason = "SDK module exit symbol")]
#[cfg_attr(target_os = "macos", unsafe(export_name = "bundleExit"))]
#[cfg_attr(target_os = "linux", unsafe(export_name = "ModuleExit"))]
#[cfg_attr(windows, unsafe(export_name = "ExitDll"))]
extern "system" fn exit() -> bool {
    true
}

// SAFETY: The host takes ownership of one factory reference.
#[expect(unsafe_code, reason = "SDK factory symbol")]
#[unsafe(export_name = "GetPluginFactory")]
extern "system" fn factory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .map_or(ptr::null_mut(), ComPtr::into_raw)
}
