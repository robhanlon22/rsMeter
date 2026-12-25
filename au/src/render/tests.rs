//! Exercise the AU render callback, including loaned buffers and failed pulls.
use super::*;
use std::{cell::Cell, ffi::c_void};

const N: u32 = 1882;

#[derive(Default)]
struct SourceState {
    pulls: Cell<u32>,
    silent: Cell<bool>,
    short_right: Cell<bool>,
}

unsafe extern "C" fn pull(
    context: *mut c_void,
    flags: *mut Flags,
    _: *const AudioTimeStamp,
    _: u32,
    frames: u32,
    data: *mut AudioBufferList,
) -> i32 {
    // SAFETY: The test unit uses a live SourceState and two preallocated f32 planes.
    unsafe {
        let state = &*context.cast::<SourceState>();
        state.pulls.set(state.pulls.get() + 1);
        if state.silent.get() {
            (*flags).insert(Flags::UnitRenderAction_OutputIsSilence);
            return 0;
        }
        let list = &mut *data.cast::<List>();
        let value = state.pulls.get() as f32 * 0.25;
        for (out, sample) in list.buffers.iter_mut().zip([value, -value]) {
            std::slice::from_raw_parts_mut(out.mData.cast::<f32>(), frames as usize).fill(sample);
        }
        if state.short_right.get() {
            list.buffers[1].mDataByteSize -= 1;
        }
    }
    0
}

fn exercise(test: impl FnOnce(&Plugin, &SourceState)) {
    let source = SourceState::default();
    let unit = Plugin::new();
    unit.setup
        .borrow_mut()
        .set_source(Source::Callback(Handler {
            function: pull,
            context: std::ptr::from_ref(&source).cast_mut().cast(),
        }));
    assert_eq!(crate::initialize(&unit), 0);
    test(&unit, &source);
    assert_eq!(crate::uninitialize(&unit), 0);
}

fn draw(unit: &Plugin, time: u32, flags: &mut Flags) -> Result<[f32; 2], i32> {
    let mut data = List {
        count: 2,
        buffers: [AudioBuffer {
            mNumberChannels: 1,
            mDataByteSize: 0,
            mData: null_mut(),
        }; 2],
    };
    // SAFETY: Zero is valid for the timestamp's numeric fields. Only sample time is valid.
    let mut stamp: AudioTimeStamp = unsafe { std::mem::zeroed() };
    stamp.mFlags = AudioTimeStampFlags::SampleTimeValid;
    stamp.mSampleTime = f64::from(time);
    // SAFETY: The list and stamp remain live. Null plane pointers request unit storage.
    let result = unsafe {
        render(
            unit,
            Some(flags),
            Some(NonNull::from(&mut stamp)),
            0,
            N,
            Some(NonNull::from(&mut data).cast()),
        )
    };
    if result != 0 {
        return Err(result);
    }
    Ok(data.buffers.map(|b| {
        assert!(!b.mData.is_null());
        assert_eq!(b.mDataByteSize, 4 * N);
        // SAFETY: The AU lends N floats until the following render. Simulate a
        // downstream plug-in overwriting the loan in place after reading it.
        let plane = unsafe { std::slice::from_raw_parts_mut(b.mData.cast::<f32>(), N as usize) };
        let sample = plane[0];
        assert!(plane.iter().all(|s| *s == sample));
        plane.fill(123.);
        sample
    }))
}

#[test]
fn duplicate_pull_preserves_data_and_silence_without_advancing_history() {
    exercise(|unit, source| {
        let mut flags = Flags::UnitRenderAction_OutputIsSilence;
        let mut reader = unit.engine.borrow().meter.monitor().reader();
        let counts = allocation_counter::measure(|| {
            for _ in 0..2 {
                assert_eq!(draw(unit, 0, &mut flags), Ok([0.25, -0.25]));
                assert!(!flags.contains(Flags::UnitRenderAction_OutputIsSilence));
            }
            source.silent.set(true);
            for _ in 0..2 {
                flags = Flags::empty();
                assert_eq!(draw(unit, N, &mut flags), Ok([0., 0.]));
                assert!(flags.contains(Flags::UnitRenderAction_OutputIsSilence));
            }
            unit.bypass.store(true, Relaxed);
            source.silent.set(false);
            assert_eq!(draw(unit, 2 * N, &mut flags), Ok([0.75, -0.75]));
        });
        assert_eq!(counts.count_total, 0);
        assert_eq!(source.pulls.get(), 3);
        let mut peaks = vec![];
        reader.drain(|frame| peaks.push(frame.unwrap()[0].peak));
        assert_eq!(peaks, [0.5, 0.]);
        assert_eq!(crate::reset(unit, 0, 0), 0);
        assert_eq!(draw(unit, 2 * N, &mut flags), Ok([1., -1.]));
    });
}

#[test]
fn malformed_input_cannot_partially_replace_a_cached_block() {
    exercise(|unit, source| {
        let mut flags = Flags::empty();
        assert_eq!(draw(unit, 0, &mut flags), Ok([0.25, -0.25]));
        source.short_right.set(true);
        let err = au::kAudioUnitErr_FormatNotSupported;
        assert_eq!(draw(unit, N, &mut flags), Err(err));
        assert_eq!(unit.last_error.load(Relaxed), err);
        source.short_right.set(false);
        assert_eq!(draw(unit, 0, &mut flags), Ok([0.25, -0.25]));
        assert_eq!(source.pulls.get(), 2);
    });
}

#[test]
fn reusing_the_opposite_loan_preserves_both_cached_channels() {
    let mut stereo = Stereo::<f32>::new(N);
    stereo.cached[0].fill(0.25);
    stereo.cached[1].fill(-1.);
    let bytes = N * size_of::<f32>() as u32;
    let mut output = [AudioBuffer {
        mNumberChannels: 1,
        mDataByteSize: bytes,
        mData: null_mut(),
    }; 2];
    output[0].mData = stereo.scratch[1].as_mut_ptr().cast();
    // SAFETY: Left reuses a full-size loan. Right requests a new one.
    unsafe { stereo.deliver(&mut output, N as usize) };
    assert_ne!(output[0].mData, output[1].mData);
    for (out, expected) in output.iter().zip([0.25, -1.]) {
        assert_eq!(out.mDataByteSize, bytes);
        assert!(!out.mData.is_null());
        // SAFETY: The unit loans both planes until the next render.
        let data = unsafe { std::slice::from_raw_parts(out.mData.cast::<f32>(), N as usize) };
        assert!(data.iter().all(|s| *s == expected));
    }
}
