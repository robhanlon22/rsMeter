//! Real-time, transport and editor-lifetime invariants.
use rs_meter::{
    AU_SUBTYPE, AUV3_SUBTYPE, Analyzer, HISTORY, ID, KEY, Meter, NAME, PROGRAM, Precision, Scorer,
    Transport, VENDOR,
};

#[test]
fn plugin_instance_and_default_program() {
    assert_eq!(NAME, "rsMeter");
    assert_eq!(VENDOR, "rsAirwindows");
    assert_eq!(PROGRAM, "Default");
}

#[test]
fn plugin_identity_follows_the_rsairwindows_namespace() {
    assert_eq!(ID, "rsAirwindows.Meter");
    let mut key = ID.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    assert_eq!(KEY, key);
    for digit in AU_SUBTYPE.chars().rev() {
        assert_eq!(digit.to_digit(36), Some((key % 36) as u32));
        key /= 36;
    }
    assert_eq!(AU_SUBTYPE, "EOMK");
    assert_eq!(AUV3_SUBTYPE, "EOM3");
}

#[test]
fn no_allocations_in_render_or_reset() {
    let mut meter = Meter::default();
    let mut reader = meter.monitor().reader();
    let counts = allocation_counter::measure(|| {
        for size in [0, 1, 127, 128, 513, 2048, 8192, 33] {
            meter.process(Transport::Free, std::iter::repeat_n([0.5_f32, 0.25], size));
        }
        meter.reset();
        meter.process(Transport::Playing, std::iter::repeat_n([0., 1.], 1882));
    });
    assert_eq!(counts.count_total, 0);
    let mut data = Vec::new();
    reader.drain(|f| data.push(f));
    assert_eq!(data.len(), 2);
    assert!(data[0].is_none());
    assert_eq!(data[1].unwrap()[1].peak, 1.);
}

#[test]
fn planar_blocks_preserve_both_readings_across_precision_changes() {
    const N: usize = 1882;
    let mut meter = Meter::default();
    let mut reader = meter.monitor().reader();
    let left: [f64; N] = std::array::from_fn(|i| (i as f64 * 0.17).sin());
    let right: [f64; N] = std::array::from_fn(|i| (i as f64 * 0.04).cos() * 0.5);
    let mut reference = Analyzer::new(44100., Precision::Double).unwrap();
    let mut expected = Vec::new();
    for i in 0..N * 2 {
        // The initial silence uses the same coefficients in either path
        // for all nonzero state (the running zero-crossing interval).
        let pair = if i < 17 {
            [0.; 2]
        } else {
            [left[i % N], right[i % N]]
        };
        expected.extend(reference.push(pair));
    }
    let counts = allocation_counter::measure(|| {
        meter.process_planar(Transport::Free, [&[0.0_f32; 19], &[0.0; 17]]);
        meter.set_precision(Precision::Double);
        meter.process_planar(Transport::Playing, [&left[17..], &right[17..]]);
        for (l, r) in left.chunks(127).zip(right.chunks(127)) {
            meter.set_precision(Precision::Double);
            meter.process_planar(Transport::Free, [l, r]);
        }
    });
    assert_eq!(counts.count_total, 0);
    let mut actual = Vec::new();
    reader.drain(|frame| actual.push(frame.unwrap()));
    assert_eq!(actual, expected);
}

#[test]
fn hold_and_inverse_transport_freeze_partial_windows() {
    let mut meter = Meter::default();
    let monitor = meter.monitor();
    let mut reader = monitor.reader();
    let samples = |n| std::iter::repeat_n([0.25, -0.125], n);
    meter.process(Transport::Free, samples(941));
    monitor.toggle();
    meter.process(Transport::Playing, samples(5000));
    assert!(monitor.paused());
    reader.drain(|_| panic!("hold advanced the meter"));
    meter.process(Transport::Stopped, samples(941));
    assert!(!monitor.paused());
    let mut frames = Vec::new();
    reader.drain(|frame| frames.push(frame.unwrap()));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0][0].peak, 0.5);
    monitor.follow();
    meter.process(Transport::Stopped, samples(3000));
    assert!(monitor.paused());
    meter.process(Transport::Playing, samples(1882));
    monitor.clear();
    for cursor in [&mut reader, &mut monitor.reader()] {
        let mut resets = 0;
        cursor.drain(|data| {
            assert!(data.is_none(), "reset replayed stale measurements");
            resets += 1;
        });
        assert_eq!(resets, 1);
    }
}

#[test]
fn independent_readers_pick_up_the_latest_sweep_after_overrun() {
    let mut meter = Meter::default();
    let monitor = meter.monitor();
    let mut first = monitor.reader();
    meter.prepare(8000., Precision::Single).unwrap();
    let window = Analyzer::new(8000., Precision::Single)
        .unwrap()
        .window_samples();
    for i in 0..HISTORY + 1 {
        let v = (i + 1) as f32 / 8192.;
        meter.process(
            Transport::Playing,
            std::iter::repeat_n([v, -v], window as usize),
        );
    }
    let mut second = monitor.reader();
    for reader in [&mut first, &mut second] {
        let mut frames = Vec::new();
        reader.drain(|frame| frames.push(frame));
        assert_eq!(frames.len(), HISTORY + 1);
        assert!(frames[0].is_none());
        assert_eq!(frames[1].unwrap()[0].peak, (2_f32 / 8192.).sqrt());
        assert_eq!(
            frames[HISTORY].unwrap()[1].peak,
            ((HISTORY + 1) as f32 / 8192.).sqrt()
        );
        reader.drain(|_| panic!("a frame was delivered twice"));
    }
}

#[test]
fn analysis_recovers_after_nonfinite_and_extreme_inputs() {
    for rate in [0., 1., f64::NAN, f64::INFINITY, 1_536_001.] {
        assert!(Analyzer::new(rate, Precision::Single).is_err());
    }
    let mut analyzer = Analyzer::new(44100., Precision::Double).unwrap();
    let mut scorer = Scorer::default();
    for v in [
        f64::NAN,
        f64::INFINITY,
        f64::MAX,
        f64::MIN_POSITIVE,
        0.,
        0.25,
    ] {
        let frames: Vec<_> = (0..1882).filter_map(|_| analyzer.push([v, -v])).collect();
        let frame = frames[0];
        let column = scorer.advance(frame);
        assert!(column.tone.iter().all(|c| c.is_finite()));
        for beam in [column.zero, column.level, column.slew] {
            assert!(beam.position.is_finite() && beam.width.is_finite());
        }
        assert!(scorer.balance().score.is_none_or(f64::is_finite));
        if v == 0.25 {
            assert_eq!(frame[0].peak, 0.5);
        }
    }
}

#[test]
fn fractional_rates_preserve_the_window_boundary() {
    for precision in [Precision::Single, Precision::Double] {
        for (rate, samples) in [
            (1000., 43),
            (1234.5678, 53),
            (12345.678, 527),
            (768000., 32758),
            (1_234_567.8, 52659),
        ] {
            let mut analyzer = Analyzer::new(rate, precision).unwrap();
            assert_eq!(analyzer.window_samples(), samples);
            for _ in 1..samples {
                assert!(analyzer.push([0.25, -0.125]).is_none());
            }
            let [left, right] = analyzer.push([0.25, -0.125]).unwrap();
            assert_eq!(left.peak, 0.5);
            assert_eq!(right.peak, 0.125_f32.sqrt());
            assert_eq!(left.slew, (0.25 / 32000. * rate) as f32);
        }
    }
}

#[test]
fn readers_never_mix_channels_while_slots_are_replaced() {
    let mut meter = Meter::default();
    meter.prepare(1000., Precision::Single).unwrap();
    let monitor = meter.monitor();
    let windows = HISTORY * 3;
    let window = Analyzer::new(1000., Precision::Single)
        .unwrap()
        .window_samples();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            for index in 1..=windows {
                let sample = index as f32 / 16384.;
                meter.process(
                    Transport::Free,
                    std::iter::repeat_n([sample, -sample], window as usize),
                );
            }
        });
        let read = || {
            let mut cursor = monitor.reader();
            let mut last = 0.;
            loop {
                let finished = writer.is_finished();
                cursor.drain(|item| {
                    if let Some([left, right]) = item {
                        assert_eq!(left.peak, right.peak);
                        assert!(left.peak > last, "repeated or out-of-order reading");
                        last = left.peak;
                    }
                });
                if finished {
                    break;
                }
                std::thread::yield_now();
            }
            assert_eq!(last, (windows as f32 / 16384.).sqrt());
        };
        std::thread::scope(|readers| {
            readers.spawn(read);
            readers.spawn(read);
        });
        writer.join().unwrap();
    });
}
