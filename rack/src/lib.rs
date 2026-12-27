//! Analysis and display for the Rack 2 module. Rack copies cables directly.
//! Rust normalizes only the selected pair from volts to full scale.
//! The engine and the panel hold separate allocations and share Meter's history.
use rs_meter::{Meter, Monitor, Precision, Transport};
use rs_meter_plot::{Paper, Quad, Sweep, directions};

#[expect(unsafe_code, reason = "Private C ABI for the sibling Rack SDK bridge")]
mod abi;

#[derive(Default)]
struct Audio {
    meter: Meter,
    rate: Option<f32>,
}

impl Audio {
    fn sample(&mut self, rate: f32, volts: Option<[f32; 2]>, hold: bool, reset: bool) {
        if self.rate != Some(rate) {
            if self
                .meter
                .prepare(f64::from(rate), Precision::Single)
                .is_err()
            {
                self.meter.reset();
                self.rate = None;
                return;
            }
            self.rate = Some(rate);
        } else if reset {
            self.meter.reset();
        }
        let clock = if hold {
            Transport::Stopped
        } else {
            Transport::Free
        };
        self.meter
            .process(clock, volts.map(|[l, r]| [l / 5., r / 5.]));
    }
}

// The pointer is borrowed by the panel until the next UI tick. All quad
// storage, scoring and layout work stays on Rack's display thread.
#[repr(C)]
#[derive(Default)]
struct Frame {
    quads: *const Quad,
    count: usize,
    rate: u32,
    score: i32,
    signs: [i8; 3],
    held: bool,
    changed: bool,
}

struct Screen {
    monitor: Monitor,
    sweep: Sweep,
    size: [f32; 2],
    paper: Paper,
    quads: Vec<Quad>,
}

impl Screen {
    fn new(monitor: Monitor) -> Self {
        Self {
            sweep: Sweep::new(&monitor),
            monitor,
            size: [0.; 2],
            paper: Paper::Dark,
            quads: Vec::new(),
        }
    }

    fn frame(&mut self, width: f32, height: f32, paper: Paper) -> Frame {
        let changed = self.sweep.drain() || self.size != [width, height] || self.paper != paper;
        if changed {
            self.size = [width, height];
            self.paper = paper;
            self.quads.clear();
            self.sweep
                .paint(width, height, false, paper, |quad| self.quads.push(quad));
        }
        Frame {
            quads: self.quads.as_ptr(),
            count: self.quads.len(),
            rate: self.monitor.rate(),
            score: self.sweep.balance().displayed_score().map_or(-1, i32::from),
            signs: self.sweep.tone().map_or([0; 3], directions),
            held: self.monitor.paused(),
            changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rs_meter::Analyzer;

    #[test]
    fn voltage_analysis_matches_direct_input_through_hold_and_sample_rate_changes() {
        let mut audio = Audio::default();
        let mut reader = audio.meter.monitor().reader();
        let mut screen = Screen::new(audio.meter.monitor());
        for rate in [44100., 48000., 96000., 192000.] {
            let mut analyzer = Analyzer::new(rate, Precision::Single).expect("supported");
            let n = analyzer.window_samples();
            let mut expected = None;
            let counts = allocation_counter::measure(|| {
                for i in 0..n {
                    let x = (i as f32 * 0.07).sin();
                    let volts = [5. * x, -2. * x];
                    audio.sample(rate as f32, Some(volts), false, false);
                    audio.sample(rate as f32, Some([20.; 2]), true, false);
                    expected = analyzer.push(volts.map(|v| f64::from(v / 5.)));
                }
            });
            assert_eq!(counts.count_total, 0);
            let mut observed = Vec::new();
            reader.drain(|v| observed.extend(v));
            assert_eq!(observed, [expected.expect("one complete window")]);
            let frame = screen.frame(320., 258., Paper::Dark);
            assert!(frame.held && frame.changed);
            assert_eq!(frame.rate, rate as u32);
            assert_eq!(screen.sweep.sequence(), 1);
            let held = screen.frame(320., 258., Paper::Dark);
            assert!(!held.changed);
            assert_eq!(held.quads, frame.quads);
            assert_eq!(held.count, frame.count);
            let background = screen.quads[0].fill;
            let light = screen.frame(320., 258., Paper::Light);
            assert!(light.held && light.changed);
            assert_eq!((light.count, light.score), (held.count, held.score));
            assert_ne!(screen.quads[0].fill, background);
            assert_eq!(screen.sweep.sequence(), 1);
            assert!(!screen.frame(320., 258., Paper::Light).changed);
        }
    }

    #[test]
    fn unsupported_rate_never_uses_a_stale_analyzer_clock() {
        let mut audio = Audio::default();
        let mut screen = Screen::new(audio.meter.monitor());
        for rate in [0., 44100., 0., f32::NAN, 48000.] {
            for _ in 0..2400 {
                audio.sample(rate, Some([1.; 2]), false, false);
            }
            screen.frame(320., 258., Paper::Dark);
            assert_eq!(screen.sweep.sequence(), u64::from(rate > 0.));
        }
    }

    #[test]
    fn reset_discards_partial_windows_even_under_a_hold_gate() {
        let mut audio = Audio::default();
        let mut screen = Screen::new(audio.meter.monitor());
        let n = Analyzer::new(48000., Precision::Single)
            .expect("supported")
            .window_samples();
        for _ in 0..2 * n - 1 {
            audio.sample(48000., Some([1.; 2]), false, false);
        }
        assert!(screen.frame(320., 258., Paper::Dark).changed);
        assert_eq!(screen.sweep.sequence(), 1);
        audio.sample(48000., Some([1.; 2]), true, true);
        assert!(screen.frame(320., 258., Paper::Dark).held);
        assert_eq!(screen.sweep.sequence(), 0);
        for _ in 0..n {
            audio.sample(48000., None, false, false);
        }
        audio.sample(48000., Some([1.; 2]), false, false);
        let frame = screen.frame(320., 258., Paper::Dark);
        assert!(!frame.held && !frame.changed);
        assert_eq!(frame.score, -1);
        assert_eq!(screen.sweep.sequence(), 0);
    }
}
