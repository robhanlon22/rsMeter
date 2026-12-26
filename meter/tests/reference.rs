//! A black-box comparison with Meter 0.6.8. See validation/reference.py.
use rs_meter::{Analyzer, Frame, Precision, Scorer};

#[path = "../../validation/stimulus.rs"]
mod stimulus;
use stimulus::samples;

const FIXTURES: &str = include_str!("../../validation/reference.csv");

#[test]
fn matches_upstream_audio_windows_and_display() {
    compare(FIXTURES);
    // Also check the native C++ run when invoked through xtask. libm can
    // differ in its last digits, so compare both data sets with the same rules.
    if let Some(source) = std::env::var_os("RSMETER_REFERENCE") {
        compare(&std::fs::read_to_string(source).expect("reading the fresh Meter reference"));
    }
}

fn compare(csv: &str) {
    let mut rows = csv.lines();
    let names: Vec<_> = rows.next().expect("CSV header").split(',').collect();
    assert_eq!(names.len(), 60);
    let mut checked = 0;
    for hz in [44100, 48000, 88200, 96000, 132300, 176400, 192000] {
        for (bits, precision) in [(32, Precision::Single), (64, Precision::Double)] {
            let mut analyzer = Analyzer::new(f64::from(hz), precision).expect("supported rate");
            let mut scorer = Scorer::default();
            let mut seed = 12345_u32;
            let mut n = 0;
            let period = analyzer.window_samples();
            let count = if hz == 48000 { 1344 } else { 16 };
            for w in 0..count {
                let mut frame = None;
                for i in 0..period {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let pair = samples(seed, n, w, i);
                    frame = analyzer.push(pair);
                    assert_eq!(frame.is_some(), i + 1 == period, "{hz} Hz, sample {n}");
                    n += 1;
                }
                let frame = frame.expect("completed window");
                let column = scorer.advance(frame);
                let window = w + 1;
                if w >= 16
                    && !window.is_multiple_of(32)
                    && !matches!(window, 895..=898 | 1278..=1282)
                {
                    continue;
                }
                let row: Vec<f64> = rows
                    .next()
                    .expect("reference row")
                    .split(',')
                    .map(|field| field.parse().expect("numeric reference field"))
                    .collect();
                assert_eq!(row.len(), names.len());
                let case = format!("{hz} Hz, {bits} bit, window {}", w + 1);
                assert_eq!(
                    row[..4],
                    [
                        f64::from(hz),
                        f64::from(bits),
                        f64::from(w + 1),
                        f64::from(period)
                    ],
                    "{case}"
                );
                for (i, actual) in measurements(frame).into_iter().enumerate() {
                    // Nine significant digits round-trip the original float message.
                    assert_eq!(
                        actual.to_bits(),
                        (row[i + 4] as f32).to_bits(),
                        "{case}, {}: {actual} vs {}",
                        names[i + 4],
                        row[i + 4]
                    );
                }
                let balance = scorer.balance();
                let cursor = scorer.ribbon_cursor();
                let [r, g, b] = column.tone;
                let [peak_width, slew_width, bass_width] = balance.widths;
                let values = [
                    f64::from(balance.peak),
                    f64::from(balance.slew),
                    f64::from(balance.bass),
                    f64::from(peak_width),
                    f64::from(slew_width),
                    f64::from(bass_width),
                    f64::from(r),
                    f64::from(g),
                    f64::from(b),
                    balance.flash,
                    balance.rise_progress,
                    balance.score.unwrap_or(f64::INFINITY),
                    f64::from(column.mark),
                    f64::from(column.opacity),
                    f64::from(balance.animation),
                    f64::from(balance.rising),
                    balance.progress,
                    f64::from(balance.factor),
                    f64::from(cursor.spread),
                ];
                let display = values.into_iter().chain(cursor.opacity.map(f64::from));
                assert_eq!(values.len() + cursor.opacity.len(), names.len() - 22);
                for (i, actual) in display.enumerate() {
                    let expected = row[22 + i];
                    let tolerance = 0.00002 * expected.abs().max(1.0);
                    assert!(
                        actual == expected
                            || (expected.is_finite() && (actual - expected).abs() <= tolerance),
                        "{case}, {}: {actual} vs {expected}",
                        names[22 + i]
                    );
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 322);
    assert!(rows.next().is_none());
}

fn measurements([l, r]: Frame) -> [f32; 18] {
    [
        l.peak,
        r.peak,
        l.slew,
        r.slew,
        l.zero,
        r.zero,
        l.beam_slew,
        r.beam_slew,
        l.beam_level,
        r.beam_level,
        l.beam_zero,
        r.beam_zero,
        l.departure_slew,
        r.departure_slew,
        l.departure_level,
        r.departure_level,
        l.departure_zero,
        r.departure_zero,
    ]
}
