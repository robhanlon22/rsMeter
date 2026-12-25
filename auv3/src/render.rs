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
                        Some(buffers) => block.run(buffers, meter, transport),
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
    unsafe fn run(
        mut self,
        buffers: &mut [Vec<f32>; 2],
        meter: &mut Meter,
        transport: Option<Transport>,
    ) -> i32 {
        let len = self.frames as usize;
        if len > buffers[0].len() {
            return au::kAudioUnitErr_TooManyFramesToProcess;
        }
        // SAFETY: The host provides a live output list. Check the flexible array's
        // count before accessing the second buffer.
        if unsafe { self.io.as_ref().mNumberBuffers } != 2 {
            return au::kAudioUnitErr_FormatNotSupported;
        }
        let bytes = (len * size_of::<f32>()) as u32;
        let mut input = List {
            count: 2,
            buffers: buffers.each_mut().map(|c| AudioBuffer {
                mNumberChannels: 1,
                mDataByteSize: bytes,
                mData: c.as_mut_ptr().cast(),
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
            return result;
        }
        if input.count != 2 {
            return au::kAudioUnitErr_FormatNotSupported;
        }
        // SAFETY: The pull is complete and the flags remain valid.
        let silent = unsafe {
            self.flags
                .as_ref()
                .contains(Flags::UnitRenderAction_OutputIsSilence)
        };
        for (samples, source) in buffers.iter_mut().zip(input.buffers) {
            if silent || len == 0 {
                samples[..len].fill(0.);
            } else {
                let ptr = source.mData.cast::<f32>();
                if ptr.is_null()
                    || !ptr.is_aligned()
                    || source.mDataByteSize < bytes
                    || source.mNumberChannels != 1
                {
                    return au::kAudioUnitErr_FormatNotSupported;
                }
                if ptr != samples.as_mut_ptr() {
                    // SAFETY: A successful input pull supplies len initialized samples.
                    unsafe {
                        std::ptr::copy(ptr, samples.as_mut_ptr(), len);
                    }
                }
            }
        }
        // SAFETY: The checked host list contains two writable buffer descriptors.
        let output = unsafe { &mut self.io.cast::<List>().as_mut().buffers };
        for destination in output.iter() {
            if destination.mNumberChannels != 1
                || (!destination.mData.is_null() && destination.mDataByteSize < bytes)
            {
                return au::kAudioUnitErr_FormatNotSupported;
            }
        }
        if let Some(state) = transport {
            meter.process(state, (0..len).map(|i| [buffers[0][i], buffers[1][i]]));
        }
        for (samples, destination) in buffers.iter_mut().zip(output) {
            if destination.mData.is_null() {
                destination.mData = samples.as_mut_ptr().cast();
            } else {
                // SAFETY: The destination is writable for the negotiated block. Overlap
                // is permitted when reusing a previously loaned AU buffer.
                unsafe {
                    std::ptr::copy(
                        samples.as_ptr().cast::<u8>(),
                        destination.mData.cast(),
                        bytes as usize,
                    );
                }
            }
            destination.mDataByteSize = bytes;
        }
        0
    }
}
