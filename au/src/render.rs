//! Audio Unit I/O. Buffer lists contain two planar f32 or f64 buffers,
//! supplied by either the host or the unit, including in-place operation.
use crate::setup::Setup;
use crate::{BUSY, Plugin, Status, guard, properties};
use airwindows_au_core::{List, Operation, RenderKey, Source};
use objc2_audio_toolbox::{self as au, AudioUnitRenderActionFlags as Flags};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};
use rs_meter::{Meter, Precision};
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::Ordering::Relaxed;

// Constructed only by execute for the duration of one synchronous host call.
// The timestamp and variable-size list are exclusive of our DSP storage.
struct Request {
    time: NonNull<AudioTimeStamp>,
    data: NonNull<AudioBufferList>,
    frames: u32,
    operation: Operation,
}

#[expect(
    unsafe_code,
    reason = "Borrow the timestamp and buffer list during synchronous AU callbacks"
)]
impl Request {
    fn pull<T: Default + Copy>(
        &self,
        setup: &Setup,
        flags: &mut Flags,
        kernel: &mut Stereo<T>,
    ) -> Result<List, i32> {
        let list = List {
            count: 2,
            buffers: std::array::from_fn(|ch| {
                let data = if setup.allocate[0] {
                    kernel.scratch[ch][..self.frames as usize].fill(T::default());
                    kernel.scratch[ch].as_mut_ptr().cast()
                } else {
                    null_mut()
                };
                AudioBuffer {
                    mNumberChannels: 1,
                    mDataByteSize: self.frames * size_of::<T>() as u32,
                    mData: data,
                }
            }),
        };
        // SAFETY: The host retains the source and timestamp. Scratch has
        // room for both channels unless the source supplies its own planes.
        unsafe { setup.source.pull(flags, self.time, self.frames, list) }
    }

    fn notify(&self, setup: &Setup, flags: Flags) {
        // SAFETY: The timestamp, list and registered callbacks are live.
        // No references to the host's buffers cross this call.
        unsafe {
            airwindows_au_core::notify(&setup.notify, flags, self.time, self.frames, self.data)
        }
    }

    fn output(&mut self, bytes: u32, can_allocate: bool) -> Result<&mut [AudioBuffer; 2], i32> {
        // SAFETY: The host lends a writable list for this request. We release
        // it before the next host callback and recheck after pulling input.
        unsafe { airwindows_au_core::output(&mut self.data, 2, bytes, can_allocate) }?
            .try_into()
            .map_err(|_| au::kAudioUnitErr_FormatNotSupported)
    }

    fn run<T: Copy + Default + Into<f64>>(
        &mut self,
        meter: &mut Meter,
        bypass: bool,
        setup: &Setup,
        kernel: &mut Stereo<T>,
        flags: &mut Flags,
    ) -> Status {
        let frames = self.frames as usize;
        let bytes = self.frames * size_of::<T>() as u32;
        // SAFETY: The host initializes the timestamp flags and marked fields.
        let key = unsafe {
            RenderKey::new(
                self.operation,
                self.time,
                self.frames,
                setup.source_revision,
            )
        };
        let cached = key.is_some() && key == kernel.last_render;
        let pulled = if !cached && matches!(self.operation, Operation::Render(_)) {
            if matches!(setup.source, Source::None) {
                return Err(au::kAudioUnitErr_NoConnection);
            }
            // Reject a bad destination before advancing the source.
            self.output(bytes, setup.allocate[1])?;
            Some(self.pull(setup, flags, kernel)?)
        } else {
            None
        };

        // Recheck host-owned headers after the callback. Process and cached
        // renders reach this point directly and need only this check.
        let output = self.output(bytes, setup.allocate[1])?;
        if cached {
            flags.set(Flags::UnitRenderAction_OutputIsSilence, kernel.silent);
        } else {
            let input = pulled.as_ref().map_or(&*output, |list| &list.buffers);
            let silent = flags.contains(Flags::UnitRenderAction_OutputIsSilence);
            // SAFETY: A successful pull or Process supplies the input samples.
            // Both channels are saved before any in-place output can overwrite them.
            unsafe { kernel.capture(input, frames, silent, key)? };
        }
        // SAFETY: The output descriptors were checked after the last pull.
        unsafe { kernel.deliver(output, frames) };
        // Release the host's headers before calling back for transport. The
        // analyzer reads only the private copy, even for in-place processing.
        if !cached && !bypass {
            meter.process_planar(
                setup.transport(),
                kernel.cached.each_ref().map(|p| &p[..frames]),
            );
        }
        Ok(())
    }
}

/// # Safety
/// Aligned, non-null pointers refer to a live timestamp and a writable variable-size
/// list for this call. Process requires initialized samples unless silent.
/// Installed callbacks uphold these invariants through the final notification.
#[expect(
    unsafe_code,
    reason = "Validate the raw AU callback arguments before use"
)]
unsafe fn execute(
    unit: &Plugin,
    action: Option<&mut Flags>,
    time: Option<NonNull<AudioTimeStamp>>,
    frames: u32,
    data: Option<NonNull<AudioBufferList>>,
    operation: Operation,
) -> i32 {
    let mut published = false;
    let result = guard(|| {
        let mut state = unit.engine.try_borrow_mut().map_err(|_| BUSY)?;
        let Engine { meter, buffers } = &mut *state;
        let buffers = buffers.as_mut().ok_or(au::kAudioUnitErr_Uninitialized)?;
        let setup = unit.setup.try_borrow().map_err(|_| BUSY)?;
        if matches!(operation, Operation::Render(bus) if bus != 0) {
            return Err(au::kAudioUnitErr_InvalidElement);
        }
        if frames > setup.max_frames {
            return Err(au::kAudioUnitErr_TooManyFramesToProcess);
        }
        let mut request = Request {
            time: time
                .filter(|p| p.is_aligned())
                .ok_or(au::kAudioUnitErr_InvalidParameter)?,
            data: data
                .filter(|p| p.is_aligned())
                .ok_or(au::kAudioUnitErr_InvalidParameter)?,
            frames,
            operation,
        };
        let mut empty = Flags::empty();
        let flags = action.unwrap_or(&mut empty);
        request.notify(&setup, *flags | Flags::UnitRenderAction_PreRender);
        // A failed processor still owes the host a matching PostRenderError.
        let bypass = unit.bypass.load(Relaxed);
        let result = crate::catch_failure(|| match buffers {
            Buffers::Single(stereo) => request.run(meter, bypass, &setup, stereo, flags),
            Buffers::Double(stereo) => request.run(meter, bypass, &setup, stereo, flags),
        });
        let mut post = *flags | Flags::UnitRenderAction_PostRender;
        if let Err(error) = result {
            // A PostRenderError callback can synchronously read and clear
            // LastRenderError. Publish before notifying and only once.
            unit.last_error.store(error, Relaxed);
            published = true;
            post |= Flags::UnitRenderAction_PostRenderError;
        }
        request.notify(&setup, post);
        result
    });
    if result != 0 {
        if !published {
            unit.last_error.store(result, Relaxed);
        }
        properties::changed(unit, au::kAudioUnitProperty_LastRenderError, 0, 0);
    }
    result
}

/// # Safety
/// An aligned, non-null timestamp and output list must remain valid during
/// synchronous callbacks. List storage and declared output bytes are writable.
#[expect(unsafe_code, reason = "AU render ABI")]
pub(super) unsafe extern "C" fn render(
    unit: &Plugin,
    action: Option<&mut Flags>,
    time: Option<NonNull<AudioTimeStamp>>,
    bus: u32,
    frames: u32,
    data: Option<NonNull<AudioBufferList>>,
) -> i32 {
    // SAFETY: The render contract supplies the timestamp and writable list.
    unsafe { execute(unit, action, time, frames, data, Operation::Render(bus)) }
}

/// # Safety
/// The same requirements as render apply. Non-silent input buffers must
/// contain initialized planar floats for every requested frame.
#[expect(unsafe_code, reason = "AU in-place process ABI")]
pub(super) unsafe extern "C" fn process(
    unit: &Plugin,
    action: Option<&mut Flags>,
    time: Option<NonNull<AudioTimeStamp>>,
    frames: u32,
    data: Option<NonNull<AudioBufferList>>,
) -> i32 {
    // SAFETY: The process contract also guarantees initialized input samples.
    unsafe { execute(unit, action, time, frames, data, Operation::Process) }
}

pub(super) struct Engine {
    pub(super) meter: Meter,
    pub(super) buffers: Option<Buffers>,
}

pub(super) enum Buffers {
    Single(Stereo<f32>),
    Double(Stereo<f64>),
}

pub(super) struct Stereo<T> {
    scratch: [Box<[T]>; 2],
    cached: [Box<[T]>; 2],
    last_render: Option<RenderKey>,
    silent: bool,
}

impl<T: Default + Copy> Stereo<T> {
    fn new(frames: u32) -> Self {
        let zero = |_| vec![T::default(); frames as usize].into_boxed_slice();
        Self {
            scratch: std::array::from_fn(zero),
            cached: std::array::from_fn(zero),
            last_render: None,
            silent: false,
        }
    }

    /// Non-silent planes must contain initialized samples for their declared size.
    #[expect(unsafe_code, reason = "Read the validated AU input planes")]
    unsafe fn capture(
        &mut self,
        input: &[AudioBuffer; 2],
        frames: usize,
        silent: bool,
        key: Option<RenderKey>,
    ) -> Status {
        if frames == 0 {
            return Ok(());
        }
        if silent {
            for plane in &mut self.cached {
                plane[..frames].fill(T::default());
            }
        } else {
            // Validate both channels first. A rejected pull must preserve the
            // entire cached block, including its key and silence flag.
            let bytes = frames * size_of::<T>();
            if input.iter().any(|src| {
                let ptr = src.mData.cast::<T>();
                src.mNumberChannels != 1
                    || (src.mDataByteSize as usize) < bytes
                    || ptr.is_null()
                    || !ptr.is_aligned()
            }) {
                return Err(au::kAudioUnitErr_FormatNotSupported);
            }
            for (src, dest) in input.iter().zip(&mut self.cached) {
                // SAFETY: Both planes passed the checks. The cache is private
                // and cannot overlap a host or scratch buffer.
                unsafe {
                    std::ptr::copy_nonoverlapping(src.mData.cast::<T>(), dest.as_mut_ptr(), frames);
                }
            }
        }
        self.last_render = key;
        self.silent = silent;
        Ok(())
    }

    /// Each destination is either writable for the block or requests a loan.
    #[expect(unsafe_code, reason = "Copy into validated AU output planes")]
    unsafe fn deliver(&mut self, output: &mut [AudioBuffer; 2], frames: usize) {
        let bytes = (frames * size_of::<T>()) as u32;
        // A host may reuse the previous right loan as its left destination
        // (or vice versa). Reserve the other plane for any null destination.
        let mut loans = self
            .scratch
            .each_mut()
            .map(|plane| plane.as_mut_ptr().cast());
        if output[0].mData == loans[1] || output[1].mData == loans[0] {
            loans.swap(0, 1);
        }
        for (ch, out) in output.iter_mut().enumerate() {
            if out.mData.is_null() || out.mData == loans[ch] {
                out.mData = loans[ch];
            }
            // SAFETY: Each validated destination or loan holds the block.
            // The private cache never aliases either one, even on a repeat
            // render. Use bytes for possibly unaligned host memory.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    self.cached[ch].as_ptr().cast::<u8>(),
                    out.mData.cast(),
                    bytes as usize,
                );
            }
            out.mDataByteSize = bytes;
        }
    }
}

#[forbid(unsafe_code)]
impl Engine {
    pub(super) fn prepare(&mut self, setup: &Setup) -> Status {
        let [input, output] = setup.formats;
        if input != output {
            return Err(au::kAudioUnitErr_FormatNotSupported);
        }
        self.meter
            .prepare(input.rate, input.precision)
            .map_err(|_| au::kAudioUnitErr_FormatNotSupported)?;
        self.buffers = Some(match input.precision {
            Precision::Single => Buffers::Single(Stereo::new(setup.max_frames)),
            Precision::Double => Buffers::Double(Stereo::new(setup.max_frames)),
        });
        Ok(())
    }

    pub(super) fn reset(&mut self) {
        self.meter.reset();
        match &mut self.buffers {
            Some(Buffers::Single(b)) => b.last_render = None,
            Some(Buffers::Double(b)) => b.last_render = None,
            None => {}
        }
    }
}

#[cfg(test)]
#[expect(
    unsafe_code,
    reason = "Call the AU render ABI with local lists and callbacks"
)]
mod tests;
