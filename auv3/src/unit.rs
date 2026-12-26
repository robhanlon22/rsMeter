//! AUAudioUnit subclass. The host changes formats while resources are released.
use crate::render::{Host, Render};
use airwindows_au_core::PlanarFloat;
use airwindows_auv3_core::{Busses, Internal, fail, preset};
use block2::DynBlock;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::Bool};
use objc2_audio_toolbox::{
    self as au, AUAudioUnit, AUAudioUnitBus, AUAudioUnitBusArray, AUAudioUnitPreset,
    AudioComponentDescription, AudioComponentInstantiationOptions,
};
use objc2_avf_audio::AVAudioFormat;
use objc2_core_audio_types::AudioStreamBasicDescription;
use objc2_foundation::{NSArray, NSError, NSNumber, NSObjectProtocol};
use rs_meter::Meter;

struct UnitState {
    busses: Busses,
    render: Render,
}

define_class!(
    // SAFETY: The designated initializer runs before either bus array is
    // published. Rendering retains its own state and performs no ObjC sends.
    #[unsafe(super = AUAudioUnit)]
    #[name = "RSMeterAudioUnit"]
    #[ivars = UnitState]
    struct Unit;

    // SAFETY: Inherits NSObject's protocol implementation.
    unsafe impl NSObjectProtocol for Unit {}

    impl Unit {
        // SAFETY: Both selectors expose the AU-owned immutable bus arrays.
        #[unsafe(method_id(inputBusses))]
        fn inputs(&self) -> Option<Retained<AUAudioUnitBusArray>> {
            self.ivars().busses.inputs()
        }

        #[unsafe(method_id(outputBusses))]
        fn outputs(&self) -> Option<Retained<AUAudioUnitBusArray>> {
            self.ivars().busses.outputs()
        }

        // Bus limits alone leave the AUv2 bridge advertising arbitrary paired
        // channel counts. The only valid input/output combination is 2 in, 2 out.
        #[unsafe(method_id(channelCapabilities))]
        fn channels(&self) -> Retained<NSArray<NSNumber>> {
            NSArray::from_retained_slice(&[NSNumber::new_i32(2), NSNumber::new_i32(2)])
        }

        #[unsafe(method_id(factoryPresets))]
        fn presets(&self) -> Retained<NSArray<AUAudioUnitPreset>> {
            NSArray::from_retained_slice(&[preset(0, rs_meter::PROGRAM)])
        }

        #[expect(unsafe_code, reason = "Read the format offered by AVFoundation")]
        #[unsafe(method(shouldChangeToFormat:forBus:))]
        fn accepts(&self, format: &AVAudioFormat, _: &AUAudioUnitBus) -> Bool {
            // SAFETY: The bus retains the proposed format for this call. Confirm
            // the two sides agree later, after the host has set both formats.
            unsafe {
                Bool::new(
                    !self.renderResourcesAllocated()
                        && supported(format.streamDescription().as_ref()),
                )
            }
        }

        // SAFETY: Called by the host with a nullable NSError output pointer.
        #[expect(unsafe_code, reason = "Allocate native AU resources and report NSError")]
        #[unsafe(method(allocateRenderResourcesAndReturnError:))]
        fn allocate(&self, error: *mut *mut NSError) -> Bool {
            // SAFETY: Forward the original NSError pointer to the superclass.
            let ok: Bool =
                unsafe { msg_send![super(self), allocateRenderResourcesAndReturnError: error] };
            if ok.as_bool() && !self.configure() {
                // SAFETY: Unwind the successful superclass allocation, and return
                // an autoreleased error if requested by the host.
                unsafe {
                    let () = msg_send![super(self), deallocateRenderResources];
                    fail(error, au::kAudioUnitErr_FormatNotSupported);
                }
                Bool::NO
            } else {
                ok
            }
        }

        #[expect(unsafe_code, reason = "Release native AU resources")]
        #[unsafe(method(deallocateRenderResources))]
        fn release_resources(&self) {
            self.ivars().render.release();
            // SAFETY: AUAudioUnit pairs this with the successful allocation.
            let () = unsafe { msg_send![super(self), deallocateRenderResources] };
        }

        #[unsafe(method(reset))]
        fn clear(&self) {
            self.ivars().render.reset();
        }

        #[unsafe(method(shouldBypassEffect))]
        fn bypass(&self) -> Bool {
            Bool::new(self.ivars().render.bypass())
        }

        #[unsafe(method(setShouldBypassEffect:))]
        fn set_bypass(&self, value: Bool) {
            self.ivars().render.set_bypass(value.as_bool());
        }

        // SAFETY: Return the unit-owned +0 block pointer for the lifetime of
        // this audio unit. The host can copy and retain the block separately.
        #[unsafe(method(internalRenderBlock))]
        fn block(&self) -> *mut DynBlock<Internal> {
            self.ivars().render.block()
        }
    }
);

#[expect(
    unsafe_code,
    reason = "Construct and configure the AUAudioUnit and its buses"
)]
pub(super) unsafe fn make(
    desc: AudioComponentDescription,
    meter: Meter,
    error: *mut *mut NSError,
) -> Option<Retained<AUAudioUnit>> {
    let object = Unit::alloc().set_ivars(UnitState {
        busses: Busses::default(),
        render: Render::new(meter),
    });
    // SAFETY: Newly allocated AUAudioUnit subclass with initialized ivars.
    // The host supplies a valid error slot or null.
    let unit: Option<Retained<Unit>> = unsafe {
        msg_send![
            super(object), initWithComponentDescription: desc,
            options: AudioComponentInstantiationOptions::empty(), error: error
        ]
    };
    let unit = unit?;
    // SAFETY: Install this unit's stereo busses once with the caller's error
    // slot, then set the preset before publishing the initialized unit.
    unsafe {
        unit.ivars().busses.install(&unit, false, error)?;
        unit.setCurrentPreset(Some(&preset(0, rs_meter::PROGRAM)));
    }
    Some(unit.into_super())
}

fn supported(fmt: &AudioStreamBasicDescription) -> bool {
    rs_meter::SAMPLE_RATES.contains(&fmt.mSampleRate)
        && *fmt == PlanarFloat::F32.stream(fmt.mSampleRate, 2)
}

impl Unit {
    #[expect(
        unsafe_code,
        reason = "Query AU transport and allocate render resources"
    )]
    fn configure(&self) -> bool {
        let state = self.ivars();
        let Some([fmt, output]) = state.busses.descriptions() else {
            return false;
        };
        if fmt != output || !supported(&fmt) {
            return false;
        }
        // SAFETY: This runs at allocation while the host's transport block is
        // stable. Host retains the block for the render thread.
        unsafe {
            state.render.prepare(
                fmt.mSampleRate,
                self.maximumFramesToRender(),
                Host::retain(self.transportStateBlock()),
            )
        }
    }
}
