//! Property validation and Core Foundation ownership at the AU boundary.
use crate::setup::{Callback, Format, Source};
use crate::{BUSY, Plugin, Status, guard, state, view};
use objc2_audio_toolbox::{
    self as au, AUChannelInfo, AUPreset, AudioUnit, AudioUnitCocoaViewInfo, AudioUnitConnection,
    HostCallbackInfo,
};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, kAudioFormatFlagIsNonInterleaved,
    kAudioFormatFlagsNativeFloatPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use rs_meter::Precision;
use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::ptr::NonNull;
use std::sync::atomic::Ordering::Relaxed;

const GLOBAL: u32 = au::kAudioUnitScope_Global;
const INPUT: u32 = au::kAudioUnitScope_Input;
const OUTPUT: u32 = au::kAudioUnitScope_Output;
const INVALID: i32 = au::kAudioUnitErr_InvalidPropertyValue;

type ListenerProc = unsafe extern "C" fn(*mut c_void, AudioUnit, u32, u32, u32);

#[derive(Clone, Copy)]
pub(super) struct Listener {
    id: u32,
    function: ListenerProc,
    context: *mut c_void,
}

/// # Safety
/// The host must keep the callback and context valid through removal or close.
#[expect(unsafe_code, reason = "Register a host-owned AU listener")]
pub(super) unsafe extern "C" fn listen(
    unit: &Plugin,
    id: u32,
    function: Option<ListenerProc>,
    context: *mut c_void,
) -> i32 {
    guard(|| {
        let function = function.ok_or(INVALID)?;
        unit.listeners
            .try_borrow_mut()
            .map_err(|_| BUSY)?
            .push(Listener {
                id,
                function,
                context,
            });
        Ok(())
    })
}

fn unregister(
    unit: &Plugin,
    id: u32,
    function: Option<ListenerProc>,
    context: Option<*mut c_void>,
) -> i32 {
    guard(|| {
        let function = function.ok_or(INVALID)?;
        unit.listeners
            .try_borrow_mut()
            .map_err(|_| BUSY)?
            .retain(|listener| {
                listener.id != id
                    || !std::ptr::fn_addr_eq(listener.function, function)
                    || context.is_some_and(|ctx| ctx != listener.context)
            });
        Ok(())
    })
}

pub(super) extern "C" fn remove(unit: &Plugin, id: u32, function: Option<ListenerProc>) -> i32 {
    unregister(unit, id, function, None)
}

pub(super) extern "C" fn remove_exact(
    unit: &Plugin,
    id: u32,
    function: Option<ListenerProc>,
    context: *mut c_void,
) -> i32 {
    unregister(unit, id, function, Some(context))
}

#[expect(unsafe_code, reason = "Call the registered AU property listeners")]
pub(super) fn changed(unit: &Plugin, id: u32, scope: u32, elem: u32) {
    if let Ok(listeners) = unit.listeners.try_borrow() {
        for listener in listeners.iter().filter(|l| l.id == id) {
            // SAFETY: registration keeps this host callback and its opaque
            // context live until removal. Never hold processing state here.
            unsafe {
                (listener.function)(listener.context, unit.instance, id, scope, elem);
            }
        }
    }
}

fn stream(Format { rate, precision }: Format) -> AudioStreamBasicDescription {
    let bytes = match precision {
        Precision::Single => size_of::<f32>() as u32,
        Precision::Double => size_of::<f64>() as u32,
    };
    AudioStreamBasicDescription {
        mSampleRate: rate,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagsNativeFloatPacked | kAudioFormatFlagIsNonInterleaved,
        mBytesPerPacket: bytes,
        mFramesPerPacket: 1,
        mBytesPerFrame: bytes,
        mChannelsPerFrame: 2,
        mBitsPerChannel: 8 * bytes,
        mReserved: 0,
    }
}

// The three property selectors share this contract.
fn spec(id: u32, scope: u32, elem: u32) -> Result<(u32, bool), i32> {
    if elem != 0 {
        return Err(au::kAudioUnitErr_InvalidElement);
    }
    if scope > OUTPUT {
        return Err(au::kAudioUnitErr_InvalidScope);
    }
    let (size, write) = match (id, scope) {
        (au::kAudioUnitProperty_PresentPreset, GLOBAL) => (size_of::<AUPreset>(), true),
        (au::kAudioUnitProperty_ClassInfo, GLOBAL) => (size_of::<*const CFType>(), true),
        (au::kAudioUnitProperty_MakeConnection, INPUT) => (size_of::<AudioUnitConnection>(), true),
        (au::kAudioUnitProperty_SampleRate, INPUT | OUTPUT) => (size_of::<f64>(), true),
        (au::kAudioUnitProperty_ParameterList, _) => (0, false),
        (au::kAudioUnitProperty_CocoaUI, GLOBAL) => (size_of::<AudioUnitCocoaViewInfo>(), false),
        (au::kAudioUnitProperty_HostCallbacks, GLOBAL) => (size_of::<HostCallbackInfo>(), true),
        (au::kAudioUnitProperty_StreamFormat, INPUT | OUTPUT) => {
            (size_of::<AudioStreamBasicDescription>(), true)
        }
        (au::kAudioUnitProperty_ElementCount, _)
        | (au::kAudioUnitProperty_InPlaceProcessing, GLOBAL) => (size_of::<u32>(), false),
        (au::kAudioUnitProperty_Latency | au::kAudioUnitProperty_TailTime, GLOBAL) => {
            (size_of::<f64>(), false)
        }
        (au::kAudioUnitProperty_SupportedNumChannels, GLOBAL) => {
            (size_of::<AUChannelInfo>(), false)
        }
        (
            au::kAudioUnitProperty_MaximumFramesPerSlice | au::kAudioUnitProperty_BypassEffect,
            GLOBAL,
        )
        | (au::kAudioUnitProperty_ShouldAllocateBuffer, INPUT | OUTPUT) => (size_of::<u32>(), true),
        (au::kAudioUnitProperty_LastRenderError, GLOBAL) => (size_of::<i32>(), false),
        (au::kAudioUnitProperty_SetRenderCallback, INPUT) => (size_of::<Callback>(), true),
        _ => return Err(au::kAudioUnitErr_InvalidProperty),
    };
    Ok((u32::try_from(size).map_err(|_| INVALID)?, write))
}

pub(super) extern "C" fn info(
    _: &Plugin,
    id: u32,
    scope: u32,
    elem: u32,
    size: Option<&mut MaybeUninit<u32>>,
    writable: Option<&mut MaybeUninit<u8>>,
) -> i32 {
    guard(|| {
        let (len, write) = spec(id, scope, elem)?;
        if let Some(size) = size {
            size.write(len);
        }
        if let Some(writable) = writable {
            writable.write(u8::from(write));
        }
        Ok(())
    })
}

// Output storage comes from C and may have arbitrary alignment. Check the
// selected SDK type against the advertised size before touching host memory.
#[expect(unsafe_code, reason = "Write a possibly unaligned AU result")]
fn write<T: Copy>(output: &mut [MaybeUninit<u8>], value: T) -> Status {
    if output.len() != size_of::<T>() {
        return Err(INVALID);
    }
    // SAFETY: The exclusive slice covers exactly one T, including any padding.
    unsafe { output.as_mut_ptr().cast::<T>().write_unaligned(value) };
    Ok(())
}

/// # Safety
/// Data must hold the declared number of writable bytes. Core Foundation
/// property values are returned at +1 for the caller to release.
#[expect(unsafe_code, reason = "Borrow the AU property output storage")]
pub(super) unsafe extern "C" fn get(
    unit: &Plugin,
    id: u32,
    scope: u32,
    elem: u32,
    data: *mut c_void,
    size: &mut u32,
) -> i32 {
    guard(|| {
        let (len, _) = spec(id, scope, elem)?;
        if *size < len || (len > 0 && data.is_null()) {
            return Err(INVALID);
        }
        *size = len;
        if len == 0 {
            return Ok(());
        }
        let bus = scope.saturating_sub(1) as usize;
        // SAFETY: The host supplies the checked number of writable bytes.
        // MaybeUninit permits an uninitialized result and C struct padding.
        let output =
            unsafe { std::slice::from_raw_parts_mut(data.cast::<MaybeUninit<u8>>(), len as usize) };
        // A setup edit can itself prevent rendering. The error listener
        // must still be able to read and consume that failure.
        if id == au::kAudioUnitProperty_LastRenderError {
            return write(output, unit.last_error.swap(0, Relaxed));
        }
        let setup = unit.setup.try_borrow().map_err(|_| BUSY)?;
        match id {
            au::kAudioUnitProperty_ClassInfo => write(output, state::save(unit)?),
            au::kAudioUnitProperty_PresentPreset => {
                let name = unit.preset_name.try_borrow().map_err(|_| BUSY)?;
                // PresentPreset transfers a +1 string reference to the host.
                write(
                    output,
                    AUPreset {
                        presetNumber: -1,
                        presetName: CFRetained::into_raw(CFString::from_str(&name)).as_ptr(),
                    },
                )
            }
            au::kAudioUnitProperty_SampleRate => write(output, setup.formats[bus].rate),
            au::kAudioUnitProperty_CocoaUI => write(output, view::info()?),
            au::kAudioUnitProperty_HostCallbacks => write(output, setup.host),
            au::kAudioUnitProperty_StreamFormat => write(output, stream(setup.formats[bus])),
            au::kAudioUnitProperty_ElementCount => write(output, 1u32),
            au::kAudioUnitProperty_Latency | au::kAudioUnitProperty_TailTime => write(output, 0f64),
            au::kAudioUnitProperty_SupportedNumChannels => write(
                output,
                AUChannelInfo {
                    inChannels: 2,
                    outChannels: 2,
                },
            ),
            au::kAudioUnitProperty_MaximumFramesPerSlice => write(output, setup.max_frames),
            au::kAudioUnitProperty_BypassEffect => {
                write(output, u32::from(unit.bypass.load(Relaxed)))
            }
            au::kAudioUnitProperty_InPlaceProcessing => write(output, 0u32),
            au::kAudioUnitProperty_ShouldAllocateBuffer => {
                write(output, u32::from(setup.allocate[bus]))
            }
            _ => Err(au::kAudioUnitErr_InvalidProperty),
        }
    })
}

fn supported_rate(rate: f64) -> Result<f64, i32> {
    if !rs_meter::SAMPLE_RATES.contains(&rate) {
        return Err(au::kAudioUnitErr_FormatNotSupported);
    }
    Ok(rate)
}

fn validate(description: AudioStreamBasicDescription) -> Result<Format, i32> {
    let format = Format {
        rate: supported_rate(description.mSampleRate)?,
        precision: match description.mBytesPerFrame {
            4 => Precision::Single,
            8 => Precision::Double,
            _ => return Err(au::kAudioUnitErr_FormatNotSupported),
        },
    };
    if description != stream(format) {
        return Err(au::kAudioUnitErr_FormatNotSupported);
    }
    Ok(format)
}

fn connect(
    unit: &Plugin,
    source: AudioUnitConnection,
    read_format: impl FnOnce(&mut AudioStreamBasicDescription, &mut u32) -> i32,
) -> Status {
    if source.destInputNumber != 0 {
        return Err(au::kAudioUnitErr_InvalidElement);
    }
    if source.sourceAudioUnit.is_null() {
        unit.setup
            .try_borrow_mut()
            .map_err(|_| BUSY)?
            .set_source(Source::None);
        return Ok(());
    }

    // The upstream unit can call back into us. Query it before borrowing
    // setup, then publish the validated input format and source together.
    let mut format = stream(Format {
        rate: 0.,
        precision: Precision::Single,
    });
    let expected = size_of_val(&format) as u32;
    let mut size = expected;
    let status = read_format(&mut format, &mut size);
    if status != 0 {
        return Err(status);
    }
    if size != expected {
        return Err(INVALID);
    }
    let format = validate(format)?;
    let mut setup = unit.setup.try_borrow_mut().map_err(|_| BUSY)?;
    let format_changed = setup.formats[0] != format;
    if format_changed && unit.initialized()? {
        return Err(au::kAudioUnitErr_Initialized);
    }
    setup.formats[0] = format;
    setup.set_source(Source::Connection(source));
    drop(setup);
    if format_changed {
        changed(unit, au::kAudioUnitProperty_StreamFormat, INPUT, 0);
    }
    Ok(())
}

/// # Safety
/// Non-null data must describe the SDK property type for the advertised
/// size. `ClassInfo` must be a valid Core Foundation property list and a
/// non-null `PresentPreset` name must be a live CF object. The host keeps
/// connections and callback contexts live until replacement or close.
#[expect(
    unsafe_code,
    reason = "Decode the host ABI for the selected AU property"
)]
pub(super) unsafe extern "C" fn set(
    unit: &Plugin,
    id: u32,
    scope: u32,
    elem: u32,
    data: *const c_void,
    size: u32,
) -> i32 {
    guard(|| {
        let (len, writable) = spec(id, scope, elem)?;
        if !writable {
            return Err(au::kAudioUnitErr_PropertyNotWritable);
        }
        // Before transportStateProc2 was added, the host callback structure
        // stopped after the first transport function pointer.
        if id == au::kAudioUnitProperty_HostCallbacks {
            let legacy = std::mem::offset_of!(HostCallbackInfo, transportStateProc2) as u32;
            if data.is_null() || (size != legacy && size != len) {
                return Err(INVALID);
            }
            let mut setup = unit.setup.try_borrow_mut().map_err(|_| BUSY)?;
            setup.host.transportStateProc2 = None;
            // SAFETY: Both accepted SDK sizes contain whole pointer fields. The
            // host keeps these functions and the callback context alive.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    data.cast::<u8>(),
                    (&raw mut setup.host).cast(),
                    size as usize,
                );
            }
            return Ok(());
        }
        if size != len || data.is_null() {
            return Err(INVALID);
        }
        let bus = scope.saturating_sub(1) as usize;
        match id {
            au::kAudioUnitProperty_ClassInfo => {
                // SAFETY: ClassInfo supplies a live property list. Its dictionaries
                // have string keys and CFType values. Check the container here,
                // then let the safe decoder check each individual value.
                let dictionary: &state::Preset = unsafe {
                    let object = data.cast::<*const CFType>().read_unaligned();
                    object
                        .as_ref()
                        .and_then(CFType::downcast_ref::<CFDictionary>)
                        .ok_or(INVALID)?
                        .cast_unchecked()
                };
                state::load(unit, dictionary)?;
                changed(unit, au::kAudioUnitProperty_PresentPreset, GLOBAL, 0);
            }
            au::kAudioUnitProperty_PresentPreset => {
                // SAFETY: spec validated the SDK layout. The host keeps a
                // non-null name alive during this call. Copy it before returning.
                let preset = unsafe { data.cast::<AUPreset>().read_unaligned() };
                if preset.presetNumber >= 0 {
                    // No factory presets. A negative number names a user preset.
                    return Err(INVALID);
                }
                // SAFETY: Check the borrowed object's type before reading its text.
                let name = unsafe { preset.presetName.cast::<CFType>().as_ref() }
                    .and_then(CFType::downcast_ref::<CFString>)
                    .ok_or(INVALID)?;
                *unit.preset_name.try_borrow_mut().map_err(|_| BUSY)? = name.to_string();
            }
            au::kAudioUnitProperty_BypassEffect => {
                // SAFETY: spec validated the UInt32 input size.
                let bypass = unsafe { data.cast::<u32>().read_unaligned() };
                unit.bypass.store(bypass != 0, Relaxed);
            }
            au::kAudioUnitProperty_SetRenderCallback => {
                // SAFETY: spec validated the callback layout. The registration
                // contract keeps the callback and context alive during render.
                let cb = unsafe { data.cast::<Callback>().read_unaligned() };
                unit.setup
                    .try_borrow_mut()
                    .map_err(|_| BUSY)?
                    .set_source(Source::from(cb));
            }
            au::kAudioUnitProperty_MakeConnection => {
                // SAFETY: spec validated the SDK connection size. The host
                // retains the source until disconnection.
                let source = unsafe { data.cast::<AudioUnitConnection>().read_unaligned() };
                connect(unit, source, |format, size| {
                    // SAFETY: The host retains the non-null source for this
                    // query. The output and size slots match StreamFormat.
                    unsafe {
                        au::AudioUnitGetProperty(
                            source.sourceAudioUnit,
                            au::kAudioUnitProperty_StreamFormat,
                            OUTPUT,
                            source.sourceOutputNumber,
                            NonNull::from(format).cast(),
                            NonNull::from(size),
                        )
                    }
                })?;
            }
            _ => {
                let mut setup = unit.setup.try_borrow_mut().map_err(|_| BUSY)?;
                if unit.initialized()? {
                    return Err(au::kAudioUnitErr_Initialized);
                }
                match id {
                    au::kAudioUnitProperty_SampleRate | au::kAudioUnitProperty_StreamFormat => {
                        if id == au::kAudioUnitProperty_StreamFormat {
                            // SAFETY: spec validated the SDK description size.
                            setup.formats[bus] = validate(unsafe {
                                data.cast::<AudioStreamBasicDescription>().read_unaligned()
                            })?;
                        } else {
                            // SAFETY: spec validated a Float64 input.
                            setup.formats[bus].rate =
                                supported_rate(unsafe { data.cast::<f64>().read_unaligned() })?;
                        }
                    }
                    au::kAudioUnitProperty_MaximumFramesPerSlice => {
                        // SAFETY: spec validated the UInt32 input size.
                        let max = unsafe { data.cast::<u32>().read_unaligned() };
                        if !(1..=1_048_576).contains(&max) {
                            return Err(INVALID);
                        }
                        setup.max_frames = max;
                    }
                    au::kAudioUnitProperty_ShouldAllocateBuffer => {
                        // SAFETY: spec validated the UInt32 input size.
                        setup.allocate[bus] = unsafe { data.cast::<u32>().read_unaligned() } != 0;
                    }
                    _ => return Err(au::kAudioUnitErr_InvalidProperty),
                }
            }
        }
        changed(unit, id, scope, elem);
        Ok(())
    })
}
