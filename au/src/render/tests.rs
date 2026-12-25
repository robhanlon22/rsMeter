//! Exercise the AU render callback, including loaned buffers and failed pulls.
use super::*;
use airwindows_au_core::Handler;
use objc2_core_audio_types::AudioTimeStampFlags;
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

fn empty_output() -> List {
    List {
        count: 2,
        buffers: [AudioBuffer {
            mNumberChannels: 1,
            mDataByteSize: 0,
            mData: null_mut(),
        }; 2],
    }
}

fn draw(unit: &Plugin, time: u32, flags: &mut Flags) -> Result<[f32; 2], i32> {
    let mut data = empty_output();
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
fn transport_can_inspect_completed_output_and_pause_only_measurement() {
    unsafe extern "C-unwind" fn stopped(
        context: *mut c_void,
        _: *mut u8,
        _: *mut u8,
        _: *mut u8,
        position: *mut f64,
        _: *mut u8,
        _: *mut f64,
        _: *mut f64,
    ) -> i32 {
        // SAFETY: The test lends its output headers and the unit releases
        // them before requesting transport. Position is a live output slot.
        unsafe {
            let list = &*context.cast::<List>();
            if list
                .buffers
                .iter()
                .all(|b| !b.mData.is_null() && b.mDataByteSize == 4 * N)
            {
                *position = f64::from(N);
            }
        }
        0
    }

    exercise(|unit, source| {
        let mut reader = unit.engine.borrow().meter.monitor().reader();
        let mut output = empty_output();
        let data = NonNull::from(&mut output);
        let original = unit.setup.borrow().host;
        let host = au::HostCallbackInfo {
            hostUserData: data.as_ptr().cast(),
            transportStateProc2: Some(stopped),
            ..original
        };
        // SAFETY: The SDK record and the output it references outlive the call
        // and registration. The original callbacks are restored below.
        let status = unsafe {
            properties::set(
                unit,
                au::kAudioUnitProperty_HostCallbacks,
                au::kAudioUnitScope_Global,
                0,
                (&raw const host).cast(),
                size_of_val(&host) as u32,
            )
        };
        assert_eq!(status, 0);
        // SAFETY: A timestamp with no valid fields disables render caching.
        let mut stamp: AudioTimeStamp = unsafe { std::mem::zeroed() };
        // SAFETY: The host supplies live headers and requests two output loans.
        let result = unsafe {
            render(
                unit,
                None,
                Some(NonNull::from(&mut stamp)),
                0,
                N,
                Some(data.cast()),
            )
        };
        unit.setup.borrow_mut().host = original;
        assert_eq!(result, 0);
        assert_eq!(source.pulls.get(), 1);
        for (buffer, expected) in output.buffers.iter().zip([0.25, -0.25]) {
            assert!(!buffer.mData.is_null());
            // SAFETY: The successful pull supplied N f32 samples per loan.
            assert_eq!(unsafe { *buffer.mData.cast::<f32>() }, expected);
        }
        reader.drain(|_| panic!("a stopped transport advanced the meter"));
    });
}

#[test]
fn shorter_host_registration_replaces_the_transport_callback() {
    use rs_meter::Transport;

    unsafe extern "C-unwind" fn playing(
        _: *mut c_void,
        playing: *mut u8,
        _: *mut u8,
        _: *mut u8,
        _: *mut f64,
        _: *mut u8,
        _: *mut f64,
        _: *mut f64,
    ) -> i32 {
        // SAFETY: Setup lends a live playing flag during the callback.
        unsafe { *playing = 1 };
        0
    }

    unsafe extern "C-unwind" fn stopped(
        _: *mut c_void,
        _: *mut u8,
        _: *mut u8,
        position: *mut f64,
        _: *mut u8,
        _: *mut f64,
        _: *mut f64,
    ) -> i32 {
        // SAFETY: Setup lends a live position slot during the callback.
        unsafe { *position = f64::from(N) };
        0
    }

    exercise(|unit, _| {
        let prefix = std::mem::offset_of!(au::HostCallbackInfo, transportStateProc2) as u32;
        let full = size_of::<au::HostCallbackInfo>() as u32;
        // Give the oversized rejection case a real trailing byte.
        #[repr(C)]
        struct Record(au::HostCallbackInfo, u8);
        let first = au::HostCallbackInfo {
            transportStateProc2: Some(playing),
            ..unit.setup.borrow().host
        };
        let replacement = Record(
            au::HostCallbackInfo {
                transportStateProc: Some(stopped),
                ..first
            },
            0,
        );
        // SAFETY: Each non-null argument covers the advertised bytes. The
        // callbacks are static and malformed sizes must fail before decoding.
        let register = |data, size| unsafe {
            properties::set(
                unit,
                au::kAudioUnitProperty_HostCallbacks,
                au::kAudioUnitScope_Global,
                0,
                data,
                size,
            )
        };
        assert_eq!(register((&raw const first).cast(), full), 0);
        let data = (&raw const replacement).cast();
        let invalid = au::kAudioUnitErr_InvalidPropertyValue;
        for size in 0..=full + 1 {
            if size != prefix && size != full {
                assert_eq!(register(data, size), invalid, "record size {size}");
            }
        }
        for size in [prefix, full] {
            assert_eq!(register(std::ptr::null(), size), invalid);
        }
        assert!(unit.setup.borrow().host.transportStateProc.is_none());
        assert_eq!(unit.setup.borrow().transport(), Transport::Playing);
        assert_eq!(register(data, prefix), 0);
        assert!(unit.setup.borrow().host.transportStateProc2.is_none());
        assert_eq!(unit.setup.borrow().transport(), Transport::Stopped);
        let mut reader = unit.engine.borrow().meter.monitor().reader();
        assert_eq!(draw(unit, 0, &mut Flags::empty()), Ok([0.25, -0.25]));
        reader.drain(|_| panic!("a stopped transport advanced the meter"));
    });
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
fn a_replaced_source_can_lend_both_planes_at_the_previous_timestamp() {
    unsafe extern "C" fn lend(
        context: *mut c_void,
        _: *mut Flags,
        _: *const AudioTimeStamp,
        _: u32,
        frames: u32,
        data: *mut AudioBufferList,
    ) -> i32 {
        // SAFETY: Our callback borrows the two live planes below for this
        // synchronous pull. The render request supplies a stereo list.
        let (planes, list) = unsafe {
            (
                &mut *context.cast::<[[f32; N as usize]; 2]>(),
                &mut *data.cast::<List>(),
            )
        };
        if frames != N || list.buffers.iter().any(|b| !b.mData.is_null()) {
            return au::kAudioUnitErr_InvalidParameter;
        }
        for (buffer, plane) in list.buffers.iter_mut().zip(planes) {
            buffer.mData = plane.as_mut_ptr().cast();
        }
        0
    }

    exercise(|unit, source| {
        let mut flags = Flags::empty();
        unit.setup.borrow_mut().allocate[1] = false;
        assert_eq!(
            draw(unit, 0, &mut flags),
            Err(au::kAudioUnitErr_FormatNotSupported)
        );
        assert_eq!(
            source.pulls.get(),
            0,
            "invalid output must not advance input"
        );
        unit.setup.borrow_mut().allocate[1] = true;
        assert_eq!(draw(unit, 0, &mut flags), Ok([0.25, -0.25]));
        let mut planes = [[0.125_f32; N as usize], [-0.75; N as usize]];
        {
            let mut setup = unit.setup.borrow_mut();
            setup.allocate[0] = false;
            setup.set_source(Source::Callback(Handler {
                function: lend,
                context: std::ptr::from_mut(&mut planes).cast(),
            }));
        }
        let counts = allocation_counter::measure(|| {
            assert_eq!(draw(unit, 0, &mut flags), Ok([0.125, -0.75]));
        });
        unit.setup.borrow_mut().set_source(Source::None);
        assert_eq!(counts.count_total, 0);
    });
}

#[test]
fn a_render_error_is_readable_once_from_the_remaining_listener() {
    struct Observer<'a> {
        unit: &'a Plugin,
        result: Cell<(u32, i32, i32)>,
    }

    unsafe extern "C" fn observe(
        context: *mut c_void,
        _: au::AudioUnit,
        id: u32,
        scope: u32,
        element: u32,
    ) {
        // SAFETY: Both registrations borrow a live Observer on this test thread.
        let observer = unsafe { &*context.cast::<Observer<'_>>() };
        let mut error = 0_i32;
        let mut size = size_of::<i32>() as u32;
        // SAFETY: LastRenderError writes one OSStatus into the supplied slot.
        let status = unsafe {
            properties::get(
                observer.unit,
                id,
                scope,
                element,
                (&raw mut error).cast(),
                &mut size,
            )
        };
        observer
            .result
            .set((observer.result.get().0 + 1, status, error));
    }

    exercise(|unit, source| {
        let id = au::kAudioUnitProperty_LastRenderError;
        let observers = [(); 2].map(|()| Observer {
            unit,
            result: Cell::default(),
        });
        let contexts = observers
            .each_ref()
            .map(|observer| std::ptr::from_ref(observer).cast_mut().cast());
        for context in contexts {
            // SAFETY: Each observer is live until its matching removal below.
            let status = unsafe { properties::listen(unit, id, Some(observe), context) };
            assert_eq!(status, 0);
        }
        assert_eq!(
            properties::remove_exact(unit, id, Some(observe), contexts[0]),
            0
        );
        source.short_right.set(true);
        let error = au::kAudioUnitErr_FormatNotSupported;
        let counts = allocation_counter::measure(|| {
            assert_eq!(draw(unit, 0, &mut Flags::empty()), Err(error));
        });
        assert_eq!(counts.count_total, 0);
        assert_eq!(unit.last_error.load(Relaxed), 0);
        assert_eq!(observers[0].result.get(), (0, 0, 0));
        assert_eq!(observers[1].result.get(), (1, 0, error));
        assert_eq!(properties::remove(unit, id, Some(observe)), 0);
        assert_eq!(draw(unit, 0, &mut Flags::empty()), Err(error));
        assert_eq!(observers[1].result.get(), (1, 0, error));
        assert_eq!(unit.last_error.load(Relaxed), error);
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
