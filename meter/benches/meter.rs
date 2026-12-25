//! Local release timings. Run with cargo bench -p rs-meter --bench meter.
use rs_meter::{HISTORY, Meter, Precision, Scorer, Transport};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

fn median(mut run: impl FnMut()) -> Duration {
    let mut times = [Duration::ZERO; 9];
    for elapsed in &mut times {
        let start = Instant::now();
        run();
        *elapsed = start.elapsed();
    }
    times.sort_unstable();
    times[times.len() / 2]
}

fn audio<T: Copy + Into<f64>>(precision: Precision, channels: &[[T; 2048]; 2]) {
    const PAIRS: usize = 1 << 20;
    let mut meter = Meter::default();
    meter.prepare(48000., precision).expect("valid rate");
    for size in [32, 128, 512, 2048] {
        let planes = channels.each_ref().map(|c| &c[..size]);
        let time = median(|| {
            for _ in 0..PAIRS / size {
                meter.process_planar(Transport::Playing, black_box(planes));
            }
            black_box(&meter);
        });
        let ns = time.as_nanos() as f64 / PAIRS as f64;
        println!("{precision:?}, {size:4} frames   {ns:.2} ns/stereo pair");
    }
    // The preceding blocks filled the history. Include the reader and scoring
    // work done on reopen, excluding GPUI and the allocator.
    let monitor = meter.monitor();
    let time = median(|| {
        let mut scorer = Scorer::default();
        let mut count = 0;
        monitor.reader().drain(|frame| {
            if let Some(frame) = frame {
                black_box(scorer.advance(frame));
                count += 1;
            }
        });
        assert_eq!(count, HISTORY);
        black_box(scorer.balance());
    });
    println!(
        "Replay {HISTORY} windows   {:.2} ms",
        time.as_secs_f64() * 1000.
    );
}

fn main() {
    let channels =
        [0.0583, 0.0917].map(|step| std::array::from_fn(|i| (i as f64 * step).sin() * 0.75));
    audio(Precision::Single, &channels.map(|c| c.map(|v| v as f32)));
    audio(Precision::Double, &channels);
}
