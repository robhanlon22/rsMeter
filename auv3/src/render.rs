//! The Objective-C layer prepares buffers and retains the host transport block.
//! Rendering itself calls only blocks and Rust, with no app or UI dispatch.
use atomic_refcell::AtomicRefCell;
use block2::{DynBlock, RcBlock};
use objc2::runtime::Bool;
use objc2_audio_toolbox::{
    self as au, AUHostTransportStateBlock, AUHostTransportStateFlags as State,
    AURenderPullInputBlock, AudioUnitRenderActionFlags as Flags,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};
use rs_meter::{Meter, Precision, Transport};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// AudioToolbox's AUInternalRenderBlock signature. The opaque event list is
/// unused because there are no automatable parameters or MIDI events.
pub(super) type Internal = dyn Fn(
    NonNull<Flags>,
    NonNull<AudioTimeStamp>,
    u32,
    isize,
    NonNull<AudioBufferList>,
    *const c_void,
    AURenderPullInputBlock,
) -> i32;

type HostBlock = dyn Fn(*mut State, *mut f64, *mut f64, *mut f64) -> Bool;
struct Host(RcBlock<HostBlock>);
// SAFETY: This specific block is supplied by AUAudioUnit explicitly for use on
// the audio thread. We copy it at allocation, use it exclusively during render,
// and release it only after the host stops rendering.
unsafe impl Send for Host {}
// SAFETY: A shared reference exposes no operations. Calling the block requires
// an exclusive borrow of Host, enforced by the non-blocking Engine guard.
unsafe impl Sync for Host {}

impl Host {
    fn state(&mut self) -> Transport {
        let mut flags = State::empty();
        let mut sample = 0.;
        let mut start = 0.;
        let mut end = 0.;
        if !self
            .0
            .call((&mut flags, &mut sample, &mut start, &mut end))
            .as_bool()
        {
            Transport::Free
        } else if flags.contains(State::Moving) {
            Transport::Playing
        } else if sample > 0. {
            Transport::Stopped
        } else {
            Transport::Free
        }
    }
}

struct Engine {
    meter: Meter,
    storage: Option<[Vec<f32>; 2]>,
    host: Option<Host>,
}

struct Shared {
    engine: AtomicRefCell<Engine>,
    bypass: AtomicBool,
}

pub(super) struct Render {
    shared: Arc<Shared>,
    block: RcBlock<Internal>,
}

impl Render {
    pub(super) fn new(meter: Meter) -> Self {
        let shared = Arc::new(Shared {
            engine: AtomicRefCell::new(Engine {
                meter,
                storage: None,
                host: None,
            }),
            bypass: AtomicBool::default(),
        });
        let state = Arc::clone(&shared);
        let block = RcBlock::new(
            move |flags, time, frames, bus, io, _events, pull: AURenderPullInputBlock| {
                if bus != 0 {
                    return au::kAudioUnitErr_InvalidElement;
                }
                // SAFETY: AUInternalRenderBlock receives either a live input block
                // for this call or null if the host has not connected the input.
                let Some(pull) = (unsafe { pull.as_ref() }) else {
                    return au::kAudioUnitErr_NoConnection;
                };
                let Ok(mut engine) = state.engine.try_borrow_mut() else {
                    return au::kAudioUnitErr_CannotDoInCurrentContext;
                };
                let Engine {
                    meter,
                    storage,
                    host,
                } = &mut *engine;
                let block = Block {
                    flags,
                    time,
                    frames,
                    io,
                    pull,
                };
                let transport = (!state.bypass.load(Relaxed))
                    .then(|| host.as_mut().map_or(Transport::Free, Host::state));
                // SAFETY: The host lends the timestamp, flags and writable output
                // list until return. Storage matches the negotiated bus format.
                unsafe {
                    match storage {
                        Some(buffers) => block.run(buffers, meter, transport).err().unwrap_or(0),
                        None => au::kAudioUnitErr_Uninitialized,
                    }
                }
            },
        );
        Self { shared, block }
    }

    pub(super) fn block(&self) -> *mut DynBlock<Internal> {
        RcBlock::as_ptr(&self.block)
    }

    pub(super) fn bypass(&self) -> bool {
        self.shared.bypass.load(Relaxed)
    }
    pub(super) fn set_bypass(&self, value: bool) {
        self.shared.bypass.store(value, Relaxed);
    }

    pub(super) unsafe fn prepare(
        &self,
        rate: f64,
        max: u32,
        callback: AUHostTransportStateBlock,
    ) -> bool {
        let Ok(mut engine) = self.shared.engine.try_borrow_mut() else {
            return false;
        };
        if !(1..=1_048_576).contains(&max) {
            return false;
        }
        if engine.meter.prepare(rate, Precision::Single).is_err() {
            return false;
        }
        // SAFETY: During allocation the AU supplies its live transport block or nil.
        engine.host = unsafe { callback.as_ref() }.map(|block| Host(block.copy()));
        engine.storage = Some(std::array::from_fn(|_| vec![0.; max as usize]));
        true
    }

    pub(super) fn reset(&self) {
        if let Ok(mut engine) = self.shared.engine.try_borrow_mut() {
            engine.meter.reset();
        }
    }

    pub(super) fn release(&self) {
        if let Ok(mut engine) = self.shared.engine.try_borrow_mut() {
            engine.storage = None;
            engine.host = None;
        }
    }
}

#[repr(C)]
struct List {
    count: u32,
    buffers: [AudioBuffer; 2],
}
const _: () =
    assert!(std::mem::offset_of!(List, buffers) == std::mem::offset_of!(AudioBufferList, mBuffers));

type Pull =
    dyn Fn(NonNull<Flags>, NonNull<AudioTimeStamp>, u32, isize, NonNull<AudioBufferList>) -> i32;

struct Block<'a> {
    flags: NonNull<Flags>,
    time: NonNull<AudioTimeStamp>,
    frames: u32,
    io: NonNull<AudioBufferList>,
    pull: &'a DynBlock<Pull>,
}

impl Block<'_> {
    /// The host lends the flags, timestamp and two writable output descriptors.
    /// Each private scratch plane holds the configured maximum frame count.
    unsafe fn run(
        mut self,
        buffers: &mut [Vec<f32>; 2],
        meter: &mut Meter,
        transport: Option<Transport>,
    ) -> Result<(), i32> {
        let len = self.frames as usize;
        if len > buffers[0].len() {
            return Err(au::kAudioUnitErr_TooManyFramesToProcess);
        }
        // SAFETY: Only read the count before pulling from the host.
        if unsafe { (*self.io.as_ptr()).mNumberBuffers } != 2 {
            return Err(au::kAudioUnitErr_FormatNotSupported);
        }
        let bytes = (len * size_of::<f32>()) as u32;
        let scratch = buffers.each_mut().map(Vec::as_mut_ptr);
        // SAFETY: The private storage and host arguments live through this call.
        let source = unsafe { self.pull_input(scratch, bytes)? };
        // SAFETY: The output list remains writable after the host callback.
        let destination = unsafe { self.destinations(scratch, bytes)? };
        if let Some(source) = source {
            if let Some(state) = transport {
                // SAFETY: Both sources are initialized, aligned and long enough.
                // The shared borrows end before any possible in-place write.
                let planes = source.map(|p| unsafe { std::slice::from_raw_parts(p, len) });
                meter.process_planar(state, planes);
            }
            // SAFETY: The block's input and output ranges were validated above.
            unsafe { transfer(source, destination, len) };
        } else {
            if let Some(state) = transport {
                meter.process(state, std::iter::repeat_n([0.; 2], len));
            }
            for out in destination {
                // SAFETY: The host or loan provides the entire writable block.
                unsafe { out.cast::<u8>().write_bytes(0, bytes as usize) };
            }
        }
        Ok(())
    }

    /// The flags and timestamp must be live. The pull may supply its own
    /// storage, or return silence without initializing either plane.
    unsafe fn pull_input(
        &mut self,
        scratch: [*mut f32; 2],
        bytes: u32,
    ) -> Result<Option<[*mut f32; 2]>, i32> {
        let mut input = List {
            count: 2,
            buffers: scratch.map(|p| AudioBuffer {
                mNumberChannels: 1,
                mDataByteSize: bytes,
                mData: p.cast(),
            }),
        };
        // SAFETY: Only this render call accesses the host flags.
        unsafe {
            self.flags
                .as_mut()
                .remove(Flags::UnitRenderAction_OutputIsSilence);
        }
        let result = self.pull.call((
            self.flags,
            self.time,
            self.frames,
            0,
            NonNull::from(&mut input).cast(),
        ));
        if result != 0 {
            return Err(result);
        }
        if input.count != 2 {
            return Err(au::kAudioUnitErr_FormatNotSupported);
        }
        // SAFETY: The pull is complete and the flags remain valid.
        let silent = unsafe {
            self.flags
                .as_ref()
                .contains(Flags::UnitRenderAction_OutputIsSilence)
        };
        if silent || self.frames == 0 {
            return Ok(None);
        }
        // Pull may replace either of the supplied planes. Validate both before
        // writing to any plane, returning a loan, or advancing the meter.
        let source = input.buffers.map(|b| b.mData.cast::<f32>());
        if input.buffers.iter().zip(source).any(|(b, p)| {
            b.mNumberChannels != 1 || b.mDataByteSize < bytes || p.is_null() || !p.is_aligned()
        }) {
            return Err(au::kAudioUnitErr_FormatNotSupported);
        }
        Ok(Some(source))
    }

    /// The host output list and any loaned storage stay valid until return.
    unsafe fn destinations(
        &mut self,
        mut scratch: [*mut f32; 2],
        bytes: u32,
    ) -> Result<[*mut f32; 2], i32> {
        // SAFETY: Recheck the variable-size list after the host callback.
        if unsafe { (*self.io.as_ptr()).mNumberBuffers } != 2 {
            return Err(au::kAudioUnitErr_FormatNotSupported);
        }
        // SAFETY: The host lends two writable descriptors until return.
        let output = unsafe { &mut self.io.cast::<List>().as_mut().buffers };
        if output
            .iter()
            .any(|b| b.mNumberChannels != 1 || (!b.mData.is_null() && b.mDataByteSize < bytes))
        {
            return Err(au::kAudioUnitErr_FormatNotSupported);
        }
        // A host can reuse one previous loan on the opposite channel. Lend
        // the remaining scratch plane to the other channel in that case.
        if output[0].mData == scratch[1].cast() || output[1].mData == scratch[0].cast() {
            scratch.swap(0, 1);
        }
        for (out, loan) in output.iter_mut().zip(scratch) {
            if out.mData.is_null() {
                out.mData = loan.cast();
            }
            out.mDataByteSize = bytes;
        }
        Ok(output.map(|b| b.mData.cast::<f32>()))
    }
}

/// The source planes are readable and aligned. Each writable destination can
/// be unaligned, independent of the sources or reuse either whole source plane.
unsafe fn transfer(src: [*mut f32; 2], dst: [*mut f32; 2], len: usize) {
    if dst[0] == src[1] && dst[0] != src[0] {
        // Read both samples first when writing left would clobber right.
        for i in 0..len {
            // SAFETY: Each plane spans len floats. Reusing a whole plane
            // preserves every subsequent pair, even when channels are swapped.
            unsafe {
                let pair = src.map(|p| p.add(i).read());
                dst[0].add(i).write_unaligned(pair[0]);
                dst[1].add(i).write_unaligned(pair[1]);
            }
        }
    } else {
        for (input, output) in src.into_iter().zip(dst) {
            if input != output {
                // SAFETY: Copy bytes so the host can supply unaligned output.
                unsafe {
                    std::ptr::copy(input.cast::<u8>(), output.cast(), len * size_of::<f32>());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
