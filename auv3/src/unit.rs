//! AUAudioUnit subclass. The host changes formats while resources are released.
use crate::{
    fail,
    render::{Host, Internal, Render},
};
use block2::DynBlock;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::Bool};
use objc2_audio_toolbox::{
    self as au, AUAudioUnit, AUAudioUnitBus, AUAudioUnitBusArray, AUAudioUnitBusType as Kind,
    AUAudioUnitPreset, AudioComponentDescription, AudioComponentInstantiationOptions,
};
use objc2_avf_audio::AVAudioFormat;
use objc2_core_audio_types::{
    AudioStreamBasicDescription, kAudioFormatFlagIsNonInterleaved,
    kAudioFormatFlagsNativeFloatPacked, kAudioFormatLinearPCM,
};
use objc2_foundation::{NSArray, NSError, NSNumber, NSObjectProtocol, NSString};
use rs_meter::Meter;
use std::cell::OnceCell;

struct UnitState {
    inputs: OnceCell<Retained<AUAudioUnitBusArray>>,
    outputs: OnceCell<Retained<AUAudioUnitBusArray>>,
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
            self.ivars().inputs.get().cloned()
        }

        #[unsafe(method_id(outputBusses))]
        fn outputs(&self) -> Option<Retained<AUAudioUnitBusArray>> {
            self.ivars().outputs.get().cloned()
        }

        // Bus limits alone leave the AUv2 bridge advertising arbitrary paired
        // channel counts. The only valid input/output combination is 2 in, 2 out.
        #[unsafe(method_id(channelCapabilities))]
        fn channels(&self) -> Retained<NSArray<NSNumber>> {
            NSArray::from_retained_slice(&[NSNumber::new_i32(2), NSNumber::new_i32(2)])
        }

        #[unsafe(method_id(factoryPresets))]
        fn presets(&self) -> Retained<NSArray<AUAudioUnitPreset>> {
            NSArray::from_retained_slice(&[default_preset()])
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

#[expect(unsafe_code, reason = "Construct the native AUAudioUnitPreset")]
fn default_preset() -> Retained<AUAudioUnitPreset> {
    // SAFETY: Set both properties on a fresh preset before publishing it.
    unsafe {
        let preset = AUAudioUnitPreset::new();
        preset.setNumber(0);
        preset.setName(&NSString::from_str(rs_meter::PROGRAM));
        preset
    }
}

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
        inputs: OnceCell::new(),
        outputs: OnceCell::new(),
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
    // SAFETY: The standard stereo format is a non-interleaved 32-bit float pair.
    let format = unsafe {
        AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), 44100., 2)
    }?;
    let state = unit.ivars();
    for (kind, slot) in [(Kind::Input, &state.inputs), (Kind::Output, &state.outputs)] {
        // SAFETY: The Objective-C bus initializer takes an AVAudioFormat and
        // NSError**. The framework bindings omit this cross-framework method.
        let bus: Option<Retained<AUAudioUnitBus>> =
            unsafe { msg_send![AUAudioUnitBus::alloc(), initWithFormat: &*format, error: error] };
        let bus = bus?;
        // SAFETY: Both one-bus arrays belong to this unit. The initializer
        // copies the supplied array and the channel-count property is retained.
        let array = unsafe {
            bus.setMaximumChannelCount(2);
            bus.setSupportedChannelCounts(Some(&NSArray::from_retained_slice(&[
                NSNumber::new_u32(2),
            ])));
            AUAudioUnitBusArray::initWithAudioUnit_busType_busses(
                AUAudioUnitBusArray::alloc(),
                &unit,
                kind,
                &NSArray::from_retained_slice(&[bus]),
            )
        };
        slot.set(array).ok()?;
    }
    // SAFETY: The unit is initialized and retains its one factory preset.
    unsafe { unit.setCurrentPreset(Some(&default_preset())) };
    Some(unit.into_super())
}

#[expect(unsafe_code, reason = "Read a borrowed AVAudioFormat description")]
fn description(busses: &AUAudioUnitBusArray) -> AudioStreamBasicDescription {
    // SAFETY: We always construct a one-bus array. The stream description is
    // valid until the retained AVAudioFormat goes out of scope.
    unsafe {
        let bus = busses.objectAtIndexedSubscript(0);
        let format: Retained<AVAudioFormat> = msg_send![&*bus, format];
        *format.streamDescription().as_ref()
    }
}

fn supported(fmt: &AudioStreamBasicDescription) -> bool {
    fmt.mChannelsPerFrame == 2
        && rs_meter::SAMPLE_RATES.contains(&fmt.mSampleRate)
        && fmt.mFormatID == kAudioFormatLinearPCM
        && fmt.mFramesPerPacket == 1
        && fmt.mBytesPerPacket == fmt.mBytesPerFrame
        && fmt.mFormatFlags
            == (kAudioFormatFlagsNativeFloatPacked | kAudioFormatFlagIsNonInterleaved)
        && fmt.mBitsPerChannel == 32
        && fmt.mBytesPerFrame == 4
}

impl Unit {
    #[expect(
        unsafe_code,
        reason = "Query AU transport and allocate render resources"
    )]
    fn configure(&self) -> bool {
        let state = self.ivars();
        let (Some(input), Some(output)) = (state.inputs.get(), state.outputs.get()) else {
            return false;
        };
        let fmt = description(input);
        if fmt != description(output) || !supported(&fmt) {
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
