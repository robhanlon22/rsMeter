use super::*;
use rs_meter::{Analyzer, Transport};
use std::mem::MaybeUninit;

// A frame-timed sequence with a time:Position containing time:frame (Long)
// and time:speed (Float). These are the wire fields, in native byte order.
const IDS: Ids = Ids {
    sequence: 1,
    object: 2,
    position: 3,
    frame: 4,
    speed: 5,
    long: 6,
    float: 7,
    frame_time: 8,
};
fn position(offset: i64, speed: f32) -> Vec<u8> {
    let mut seq = Vec::new();
    for word in [80u32, 1, 0, 0] {
        seq.extend(word.to_ne_bytes());
    }
    seq.extend(offset.to_ne_bytes());
    for word in [56u32, 2, 0, 3, 4, 0, 8, 6] {
        seq.extend(word.to_ne_bytes());
    }
    seq.extend(4096i64.to_ne_bytes());
    for word in [5u32, 0, 4, 7, speed.to_bits(), 0] {
        seq.extend(word.to_ne_bytes());
    }
    assert_eq!(seq.len(), 88);
    seq
}

#[test]
fn padding_is_unused_even_when_the_host_leaves_it_uninitialized() {
    let mut audio = Audio::new(48000.).expect("supported");
    let mut sequence: Vec<_> = position(0, 0.).into_iter().map(MaybeUninit::new).collect();
    sequence[12..16].fill(MaybeUninit::uninit()); // Sequence body pad
    sequence[84..88].fill(MaybeUninit::uninit()); // Float alignment
    audio.ports[TIME] = sequence.as_mut_ptr().cast();
    // SAFETY: All typed fields are initialized, and no audio frames are needed.
    unsafe { audio.run(0, Some(IDS)) };
    assert!(audio.meter.monitor().paused());
    audio.ports[TIME] = ptr::null_mut();
    // SAFETY: No ports connected or frames requested.
    unsafe { audio.run(0, Some(IDS)) };
    assert!(!audio.meter.monitor().paused());
}

#[test]
fn analysis_runs_freely_without_a_uri_map() {
    let mut audio = Audio::new(44100.).expect("valid rate");
    let monitor = audio.meter.monitor();
    let mut reader = monitor.reader();
    let mut stop = position(0, 0.);
    let mut samples = [0.5f32; 2048];
    let plane = samples.as_mut_ptr().cast();
    audio.ports = [plane, plane, plane, plane, stop.as_mut_ptr().cast()];
    let counts = allocation_counter::measure(|| {
        // SAFETY: Both inputs and outputs use the same in-place buffer.
        unsafe { audio.run(samples.len(), None) };
    });
    assert_eq!(counts.count_total, 0);
    assert!(!monitor.paused());
    let mut measured = false;
    reader.drain(|window| measured |= window.is_some());
    assert!(measured);
    assert_eq!(samples, [0.5; 2048]);
}

#[test]
fn stop_mid_run_and_resume_in_place_preserves_samples_and_observes_only_playback() {
    let mut audio = Audio::new(44100.).expect("valid rate");
    let monitor = audio.meter.monitor();
    let mut reader = monitor.reader();
    let mut expected = Meter::default();
    let n = Analyzer::new(44100., Precision::Single)
        .expect("valid")
        .window_samples() as usize;
    let mut left = (0..n).map(|i| i as f32 * 0.0005).collect::<Vec<_>>();
    let mut right = (0..n).map(|i| -(i as f32) * 0.00025).collect::<Vec<_>>();
    let mut l_out = vec![0.; n];
    let mut r_out = vec![0.; n];
    let mut stop = position(123, 0.);
    let mut play = position(123, -1.);
    audio.ports = [
        left.as_mut_ptr().cast(),
        right.as_mut_ptr().cast(),
        l_out.as_mut_ptr().cast(),
        r_out.as_mut_ptr().cast(),
        stop.as_mut_ptr().cast(),
    ];
    let counts = allocation_counter::measure(|| {
        // SAFETY: Four live n-frame planes and the serialized complete sequence above.
        unsafe { audio.run(n, Some(IDS)) };
    });
    assert_eq!(counts.count_total, 0);
    assert!(monitor.paused());
    assert_eq!((l_out, r_out), (left.clone(), right.clone()));
    reader.drain(|_| panic!("should still have a partial window"));
    expected.process_planar(Transport::Free, [&left[..123], &right[..123]]);
    left.fill(0.75);
    right.fill(-0.25);
    expected.process_planar(Transport::Playing, [&left[123..], &right[123..]]);
    audio.ports[2] = audio.ports[0];
    audio.ports[3] = audio.ports[1];
    audio.ports[TIME] = play.as_mut_ptr().cast();
    // SAFETY: The same live inputs are now the in-place outputs.
    unsafe { audio.run(n, Some(IDS)) };
    assert!(!monitor.paused());
    let mut actual = vec![];
    reader.drain(|v| actual.extend(v));
    let mut reference = vec![];
    expected.monitor().reader().drain(|v| reference.extend(v));
    assert_eq!(actual.len(), 1);
    assert_eq!(actual, reference);
    assert!(left.iter().all(|x| *x == 0.75));
    assert!(right.iter().all(|x| *x == -0.25));
}

#[test]
fn crossed_ports_are_bit_exact_while_held_and_disconnects_are_silent() {
    let mut audio = Audio::new(48000.).expect("supported");
    let mut left = [-0., f32::from_bits(0x7fc12345), f32::INFINITY, 1.25];
    let mut right = [0.2f32, -0.4, 0.1, 0.55];
    let before = [left, right].map(|p| p.map(f32::to_bits));
    let l = left.as_mut_ptr().cast();
    let r = right.as_mut_ptr().cast();
    audio.ports = [l, r, r, l, ptr::null_mut()];
    audio.meter.monitor().toggle();
    // SAFETY: Two four-sample input planes double as the opposite outputs.
    unsafe { audio.run(4, Some(IDS)) };
    assert_eq!([right, left].map(|p| p.map(f32::to_bits)), before);
    audio.ports[1] = ptr::null_mut();
    // SAFETY: Only the right input was disconnected. Both outputs are live.
    unsafe { audio.run(4, Some(IDS)) };
    assert_eq!(right.map(f32::to_bits), before[1]);
    assert_eq!(left, [0.; 4]);
    audio.ports.fill(ptr::null_mut());
    audio.reset();
    // SAFETY: No connected buffers, no samples requested.
    unsafe { audio.run(0, Some(IDS)) };
    assert!(Audio::new(f64::NAN).is_none());
}
