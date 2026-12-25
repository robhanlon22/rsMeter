//! Exercise pull-time buffer replacement without starting a host or editor.
use super::*;
use objc2_core_audio_types::AudioTimeStampFlags;
use std::ptr::null_mut;

const N: usize = 1882;
const BYTES: u32 = (N * size_of::<f32>()) as u32;

fn render(
    pull: &DynBlock<Pull>,
    output: &mut List,
    storage: &mut [Vec<f32>; 2],
    meter: &mut Meter,
) -> i32 {
    let mut flags = Flags::empty();
    // SAFETY: The timestamp has only numeric fields and no flags set.
    let mut time: AudioTimeStamp = unsafe { std::mem::zeroed() };
    time.mFlags = AudioTimeStampFlags::SampleTimeValid;
    let block = Block {
        flags: NonNull::from(&mut flags),
        time: NonNull::from(&mut time),
        frames: N as u32,
        io: NonNull::from(output).cast(),
        pull,
    };
    // SAFETY: The timestamp, flags, output and two private planes stay
    // live for the synchronous call to the test pull block.
    unsafe { block.run(storage, meter, Some(Transport::Playing)) }
        .err()
        .unwrap_or(0)
}

fn loan() -> List {
    List {
        count: 2,
        buffers: [AudioBuffer {
            mNumberChannels: 1,
            mDataByteSize: 0,
            mData: null_mut(),
        }; 2],
    }
}

#[test]
fn swapped_pull_keeps_both_channels_in_loaned_output_and_history() {
    let mut meter = Meter::default();
    let mut storage = [vec![0.25; N], vec![-1.; N]];
    let mut output = loan();
    let pull = RcBlock::new(|_, _, _, _, data: NonNull<AudioBufferList>| {
        // SAFETY: The render function lends two initialized planar buffers.
        unsafe { data.cast::<List>().as_mut() }.buffers.swap(0, 1);
        0
    });
    let counts = allocation_counter::measure(|| {
        assert_eq!(render(&pull, &mut output, &mut storage, &mut meter), 0);
    });
    assert_eq!(counts.count_total, 0);
    for (buf, expected) in output.buffers.iter().zip([-1., 0.25]) {
        assert_eq!(buf.mDataByteSize, BYTES);
        assert!(!buf.mData.is_null());
        // SAFETY: Successful render loans N floats until the next render.
        let actual = unsafe { std::slice::from_raw_parts(buf.mData.cast::<f32>(), N) };
        assert!(actual.iter().all(|v| *v == expected));
    }
    let mut frames = Vec::new();
    meter.monitor().reader().drain(|f| frames.extend(f));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].map(|r| r.peak), [1., 0.5]);
}

#[test]
fn invalid_second_plane_leaves_the_first_and_the_meter_untouched() {
    let mut meter = Meter::default();
    let mut storage = [vec![0.25; N], vec![-1.; N]];
    let mut output = loan();
    let pull = RcBlock::new(|_, _, _, _, data: NonNull<AudioBufferList>| {
        // SAFETY: The pull may replace the descriptors in this stereo list.
        let input = &mut unsafe { data.cast::<List>().as_mut() }.buffers;
        input[0].mData = input[1].mData;
        input[1].mDataByteSize = BYTES - 1;
        0
    });
    assert_eq!(
        render(&pull, &mut output, &mut storage, &mut meter),
        au::kAudioUnitErr_FormatNotSupported
    );
    assert!(output.buffers.iter().all(|b| b.mData.is_null()));
    assert!(storage[0].iter().all(|v| *v == 0.25));
    meter
        .monitor()
        .reader()
        .drain(|_| panic!("rejected block reached history"));
}

#[test]
fn reusing_the_opposite_loan_keeps_the_two_outputs_distinct() {
    let mut meter = Meter::default();
    let mut storage = [vec![0.25; N], vec![-1.; N]];
    let mut output = loan();
    output.buffers[0].mData = storage[1].as_mut_ptr().cast();
    output.buffers[0].mDataByteSize = BYTES;
    let pull = RcBlock::new(|_, _, _, _, _| 0);
    assert_eq!(render(&pull, &mut output, &mut storage, &mut meter), 0);
    assert_eq!(output.buffers[0].mData, storage[1].as_mut_ptr().cast());
    assert_eq!(output.buffers[1].mData, storage[0].as_mut_ptr().cast());
    assert!(storage[1].iter().all(|s| *s == 0.25));
    assert!(storage[0].iter().all(|s| *s == -1.));
}

#[test]
fn silent_pull_needs_no_input_pointers_and_still_advances_history() {
    let mut meter = Meter::default();
    let mut storage = [vec![0.25; N], vec![-1.; N]];
    let mut output = loan();
    let pull = RcBlock::new(
        |mut flags: NonNull<Flags>, _, _, _, data: NonNull<AudioBufferList>| {
            // SAFETY: This pull has exclusive access to its flags and input list.
            unsafe {
                flags
                    .as_mut()
                    .insert(Flags::UnitRenderAction_OutputIsSilence);
                *data.cast::<List>().as_mut() = loan();
            }
            0
        },
    );
    assert_eq!(render(&pull, &mut output, &mut storage, &mut meter), 0);
    assert!(storage.iter().flatten().all(|s| s.to_bits() == 0));
    let mut frames = Vec::new();
    meter.monitor().reader().drain(|f| frames.extend(f));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].map(|r| r.peak), [0.; 2]);
}
