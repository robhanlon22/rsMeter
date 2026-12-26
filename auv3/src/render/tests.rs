//! Check what reaches the analyzer through the live AUv3 render block.
use super::*;
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_audio_toolbox::{
    AUHostTransportStateFlags as State, AudioUnitRenderActionFlags as Flags,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};
use rs_meter::Monitor;
use std::ptr::{self, NonNull};

const N: usize = 1882; // One window at 44.1 kHz.
const BYTES: u32 = (N * size_of::<f32>()) as u32;

#[repr(C)]
struct Stereo {
    count: u32,
    buffers: [AudioBuffer; 2],
}

#[derive(Clone, Copy)]
enum Input {
    Swapped,
    Short,
    Silent,
}

fn render(unit: &Render, input: Input) -> i32 {
    let mut output = Stereo {
        count: 2,
        buffers: [AudioBuffer {
            mNumberChannels: 1,
            mDataByteSize: 0,
            mData: ptr::null_mut(),
        }; 2],
    };
    let pull = RcBlock::new(
        move |mut flags: NonNull<Flags>, _, _, _, data: NonNull<AudioBufferList>| {
            // SAFETY: The unit lends two writable planes for this stereo request.
            let buffers = &mut unsafe { data.cast::<Stereo>().as_mut() }.buffers;
            if matches!(input, Input::Silent) {
                // SAFETY: The pull owns the flags and may omit both silent planes.
                unsafe {
                    flags
                        .as_mut()
                        .insert(Flags::UnitRenderAction_OutputIsSilence)
                };
                for buf in buffers {
                    buf.mData = ptr::null_mut();
                    buf.mDataByteSize = 0;
                }
            } else {
                for (buf, value) in buffers.iter_mut().zip([0.25, -1.]) {
                    // SAFETY: Each supplied loan spans N aligned floats.
                    unsafe { std::slice::from_raw_parts_mut(buf.mData.cast::<f32>(), N) }
                        .fill(value);
                }
                buffers.swap(0, 1);
                if matches!(input, Input::Short) {
                    buffers[1].mDataByteSize = BYTES - 1;
                }
            }
            0
        },
    );
    let mut flags = Flags::empty();
    // SAFETY: The numeric fields are zero-valid with no timestamp flags.
    let mut time: AudioTimeStamp = unsafe { std::mem::zeroed() };
    // SAFETY: The unit owns the block for the duration of the synchronous call.
    let block = unsafe { &*unit.block() };
    let mut code = -1;
    let allocations = allocation_counter::measure(|| {
        code = block.call((
            NonNull::from(&mut flags),
            NonNull::from(&mut time),
            N as u32,
            0,
            NonNull::from(&mut output).cast(),
            ptr::null(),
            RcBlock::as_ptr(&pull),
        ));
    });
    assert_eq!(allocations.count_total, 0);
    if code != 0 {
        assert!(output.buffers.iter().all(|b| b.mData.is_null()));
        return code;
    }
    let silent = matches!(input, Input::Silent);
    assert_eq!(
        flags.contains(Flags::UnitRenderAction_OutputIsSilence),
        silent
    );
    let expected = if silent { [0_f32; 2] } else { [-1., 0.25] };
    for (buf, value) in output.buffers.iter().zip(expected) {
        assert_eq!(buf.mDataByteSize, BYTES);
        assert!(!buf.mData.is_null());
        // SAFETY: The successful render lends N floats until the next render.
        let actual = unsafe { std::slice::from_raw_parts(buf.mData.cast::<f32>(), N) };
        assert!(actual.iter().all(|v| v.to_bits() == value.to_bits()));
    }
    code
}

fn setup(host: Option<Host>) -> (Render, Monitor) {
    let meter = Meter::default();
    let monitor = meter.monitor();
    let unit = Render::new(meter);
    assert!(unit.prepare(44100., N as u32, host));
    (unit, monitor)
}

#[test]
fn swapped_pull_and_silence_publish_one_window_each() {
    let (unit, monitor) = setup(None);
    assert_eq!(render(&unit, Input::Swapped), 0);
    assert_eq!(render(&unit, Input::Silent), 0);
    let mut frames = Vec::new();
    monitor.reader().drain(|f| frames.extend(f));
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].map(|r| r.peak), [1., 0.5]);
    assert_eq!(frames[1].map(|r| r.peak), [0.; 2]);
}

#[test]
fn invalid_plane_and_bypass_leave_history_untouched() {
    let (unit, monitor) = setup(None);
    assert_eq!(
        render(&unit, Input::Short),
        au::kAudioUnitErr_FormatNotSupported
    );
    unit.set_bypass(true);
    assert_eq!(render(&unit, Input::Swapped), 0);
    monitor.reader().drain(|_| panic!("unexpected measurement"));
    unit.set_bypass(false);
    assert_eq!(render(&unit, Input::Swapped), 0);
    let mut changes = Vec::new();
    let mut reader = monitor.reader();
    reader.drain(|frame| changes.push(frame.is_some()));
    unit.reset();
    reader.drain(|frame| changes.push(frame.is_some()));
    assert_eq!(changes, [true, false]);
}

#[test]
fn unavailable_resources_reject_the_call_without_publishing() {
    let (unit, monitor) = setup(None);
    let busy = unit.shared.engine.borrow_mut();
    assert_eq!(
        render(&unit, Input::Swapped),
        au::kAudioUnitErr_CannotDoInCurrentContext
    );
    drop(busy);
    unit.release();
    assert_eq!(
        render(&unit, Input::Swapped),
        au::kAudioUnitErr_Uninitialized
    );
    monitor.reader().drain(|_| panic!("unexpected measurement"));
}

#[test]
fn stopped_transport_pauses_only_the_analyzer() {
    let stopped = RcBlock::new(|_: *mut State, sample: *mut f64, _, _| {
        // SAFETY: Host::state supplies a writable playhead position.
        unsafe { sample.write(1000.) };
        Bool::YES
    });
    // SAFETY: The immutable callback can run on any thread and is copied at allocation.
    let (unit, monitor) = setup(unsafe { Host::retain(RcBlock::as_ptr(&stopped)) });
    unit.set_bypass(true);
    assert_eq!(render(&unit, Input::Swapped), 0);
    assert!(!monitor.paused());
    unit.set_bypass(false);
    assert_eq!(render(&unit, Input::Swapped), 0);
    assert!(monitor.paused());
    monitor.reader().drain(|_| panic!("measured during stop"));
    monitor.toggle();
    assert_eq!(render(&unit, Input::Swapped), 0);
    assert!(!monitor.paused());
    let mut frames = Vec::new();
    monitor.reader().drain(|f| frames.extend(f));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].map(|r| r.peak), [1., 0.5]);

    // Reallocating without a transport block makes the source free-running.
    // The same inverted switch now holds measurement.
    unit.release();
    assert!(unit.prepare(44100., N as u32, None));
    assert_eq!(render(&unit, Input::Swapped), 0);
    assert!(monitor.paused());
}
