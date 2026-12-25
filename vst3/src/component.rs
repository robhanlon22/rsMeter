//! The host negotiates one stereo input/output pair. State contains editor size only.
use crate::{audio::Engine, view};
use atomic_refcell::AtomicRefCell;
use rs_meter::Meter;
use rs_meter_editor::{STATE_SIZE, Session};
use std::{
    ffi::{CStr, c_char},
    ptr,
};
use vst3::Steinberg::{int32, uint32};
use vst3::{
    Class, ComRef,
    Steinberg::{
        FUnknown, IBStream, IBStreamTrait, IPlugView, IPluginBaseTrait, TBool, TUID,
        Vst::{
            BusDirection, BusDirections, BusDirections_, BusInfo, BusInfo_, BusType, BusTypes_,
            ChannelContext::{IInfoListener, IInfoListenerTrait, kChannelColorKey},
            IAttributeList, IAttributeListTrait, IAudioProcessor, IComponent, IComponentHandler,
            IComponentTrait, IEditController, IEditControllerTrait, IProcessContextRequirements,
            IoMode, MediaType, MediaTypes_, ParameterInfo, RoutingInfo, String128, TChar, ViewType,
        },
        kInvalidArgument, kNotImplemented, kResultFalse, kResultOk, tresult,
    },
};

pub(super) struct Component {
    pub(super) audio: AtomicRefCell<Engine>,
    session: Session,
}

impl Component {
    pub(super) fn new() -> Self {
        let meter = Meter::default();
        let session = Session::new(meter.monitor());
        Self {
            session,
            audio: AtomicRefCell::new(Engine::new(meter)),
        }
    }
}

impl Class for Component {
    type Interfaces = (
        IComponent,
        IAudioProcessor,
        IEditController,
        IProcessContextRequirements,
        IInfoListener,
    );
}

#[expect(unsafe_code, reason = "VST3 requires unsafe initialization callbacks")]
impl IPluginBaseTrait for Component {
    unsafe fn initialize(&self, _: *mut FUnknown) -> tresult {
        kResultOk
    }
    unsafe fn terminate(&self) -> tresult {
        kResultOk
    }
}

pub(super) fn bus(media: MediaType, direction: BusDirection, index: i32) -> bool {
    media == MediaTypes_::kAudio as int32
        && index == 0
        && matches!(
            direction as BusDirections,
            BusDirections_::kInput | BusDirections_::kOutput
        )
}

#[expect(
    unsafe_code,
    reason = "VST3 bus and state callbacks use host-owned pointers"
)]
impl IComponentTrait for Component {
    unsafe fn getControllerClassId(&self, _: *mut TUID) -> tresult {
        // Single-component model. Query IEditController on this component.
        kNotImplemented
    }

    unsafe fn setIoMode(&self, _: IoMode) -> tresult {
        kResultOk
    }

    unsafe fn getBusCount(&self, media: MediaType, direction: BusDirection) -> i32 {
        i32::from(bus(media, direction, 0))
    }

    unsafe fn getBusInfo(
        &self,
        media: MediaType,
        direction: BusDirection,
        index: i32,
        out: *mut BusInfo,
    ) -> tresult {
        if !bus(media, direction, index) || out.is_null() {
            return kInvalidArgument;
        }
        let mut name = [0; 128];
        let text = if direction == BusDirections_::kInput as int32 {
            "Input"
        } else {
            "Output"
        };
        for (slot, ch) in name.iter_mut().zip(text.encode_utf16()) {
            *slot = ch;
        }
        let info = BusInfo {
            mediaType: media,
            direction,
            channelCount: 2,
            name,
            busType: BusTypes_::kMain as BusType,
            flags: BusInfo_::BusFlags_::kDefaultActive as uint32,
        };
        // SAFETY: Called with writable storage for one BusInfo.
        unsafe { out.write(info) };
        kResultOk
    }

    unsafe fn getRoutingInfo(&self, _: *mut RoutingInfo, _: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }

    unsafe fn activateBus(
        &self,
        media: MediaType,
        direction: BusDirection,
        index: i32,
        active: TBool,
    ) -> tresult {
        if !bus(media, direction, index) {
            return kInvalidArgument;
        }
        let Ok(mut engine) = self.audio.try_borrow_mut() else {
            return kResultFalse;
        };
        if direction == BusDirections_::kInput as int32 {
            engine.input = active != 0;
        } else {
            engine.output = active != 0;
        }
        kResultOk
    }

    unsafe fn setActive(&self, active: TBool) -> tresult {
        let Ok(mut engine) = self.audio.try_borrow_mut() else {
            return kResultFalse;
        };
        engine.active = active != 0;
        kResultOk
    }

    unsafe fn setState(&self, stream: *mut IBStream) -> tresult {
        let mut data = [0; STATE_SIZE];
        // SAFETY: The host lends the stream for the duration of this call.
        let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else {
            return kResultFalse;
        };
        if transfer(stream, &mut data, false) && self.session.restore(&data).is_some() {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn getState(&self, stream: *mut IBStream) -> tresult {
        // SAFETY: The host lends the stream for the duration of this call.
        let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else {
            return kResultFalse;
        };
        if transfer(stream, &mut self.session.state(), true) {
            kResultOk
        } else {
            kResultFalse
        }
    }
}

#[expect(
    unsafe_code,
    reason = "Use a borrowed VST3 IBStream for state transfer"
)]
fn transfer(stream: ComRef<'_, IBStream>, data: &mut [u8; STATE_SIZE], write: bool) -> bool {
    let mut bytes = &mut data[..];
    while !bytes.is_empty() {
        let mut count = 0;
        let ptr = bytes.as_mut_ptr().cast();
        let len = bytes.len() as i32;
        // SAFETY: The byte slice has len readable/writable bytes, and count is valid storage.
        let status = unsafe {
            if write {
                stream.write(ptr, len, &mut count)
            } else {
                stream.read(ptr, len, &mut count)
            }
        };
        if status != kResultOk || !(1..=len).contains(&count) {
            return false;
        }
        bytes = &mut bytes[count as usize..];
    }
    true
}

#[expect(unsafe_code, reason = "Borrow the host channel attributes")]
impl IInfoListenerTrait for Component {
    unsafe fn setChannelContextInfos(&self, list: *mut IAttributeList) -> tresult {
        // SAFETY: The host lends the channel attributes for the call.
        let Some(list) = (unsafe { ComRef::from_raw(list) }) else {
            return kInvalidArgument;
        };
        let mut argb = 0;
        // SAFETY: The SDK key is null-terminated and argb is writable.
        let status = unsafe { list.getInt(kChannelColorKey, &mut argb) };
        self.session
            .set_accent((status == kResultOk).then_some(argb as u32));
        kResultOk
    }
}

// No parameters or controller-specific state. Every view observes the same session.
#[expect(
    unsafe_code,
    reason = "VST3 controller ABI and host-provided view name"
)]
impl IEditControllerTrait for Component {
    unsafe fn setComponentState(&self, _: *mut IBStream) -> tresult {
        kResultOk
    }
    unsafe fn setState(&self, _: *mut IBStream) -> tresult {
        kNotImplemented
    }
    unsafe fn getState(&self, _: *mut IBStream) -> tresult {
        kNotImplemented
    }
    unsafe fn getParameterCount(&self) -> i32 {
        0
    }
    unsafe fn getParameterInfo(&self, _: i32, _: *mut ParameterInfo) -> tresult {
        kInvalidArgument
    }
    unsafe fn getParamStringByValue(&self, _: u32, _: f64, _: *mut String128) -> tresult {
        kInvalidArgument
    }
    unsafe fn getParamValueByString(&self, _: u32, _: *mut TChar, _: *mut f64) -> tresult {
        kInvalidArgument
    }
    unsafe fn normalizedParamToPlain(&self, _: u32, _: f64) -> f64 {
        0.
    }
    unsafe fn plainParamToNormalized(&self, _: u32, _: f64) -> f64 {
        0.
    }
    unsafe fn getParamNormalized(&self, _: u32) -> f64 {
        0.
    }
    unsafe fn setParamNormalized(&self, _: u32, _: f64) -> tresult {
        kInvalidArgument
    }
    unsafe fn setComponentHandler(&self, _: *mut IComponentHandler) -> tresult {
        kResultOk
    }

    unsafe fn createView(&self, name: *const c_char) -> *mut IPlugView {
        // SAFETY: Non-null view names and the SDK constant are terminated C strings.
        if name.is_null() || unsafe { CStr::from_ptr(name) != CStr::from_ptr(ViewType::kEditor) } {
            return ptr::null_mut();
        }
        view::create(self.session.clone())
    }
}
