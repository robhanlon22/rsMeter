//! AirwindowsUI's three dot clouds, beam geometry, and running balance score.
//! Advance exactly once for each measurement. Repainting is read-only.

use crate::{Frame, Reading};
use std::f32::consts::{FRAC_PI_2, PI};

// Meter mixes single and double precision throughout the score calculation.
const PHI: f64 = 1.618033988749894;
const GOLD: f32 = PHI as f32;
const BINS: usize = 14;

/// One of the black trend lines, in units of the original 600-unit plot.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beam {
    /// Y position or distance from the bottom of the lane.
    pub position: f32,
    /// Short-term deviation, also used for the moving bar's half-width.
    pub width: f32,
}

/// Color and geometry for one side of the stereo pair.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dots {
    /// Height of the peak in the center lane.
    pub peak: f32,
    /// Weight of the peak marker.
    pub peak_size: f32,
    /// Height of the slew in the lower lane.
    pub slew: f32,
    /// Weight of the slew marker.
    pub slew_size: f32,
    /// Zero-crossing position, measured downward from the top.
    pub bass: f32,
    /// Weight of the zero-crossing marker.
    pub bass_size: f32,
    /// RGB intensity of all three markers.
    pub color: [f32; 3],
    /// Height of the clipping streak for this channel.
    pub clip: f32,
}

impl Dots {
    fn new(input: Reading) -> Self {
        let peak = input.peak * 200.0;
        let slew = input.slew.sqrt() * 300.0;
        let zero = (input.zero.sqrt() * 6.0 - 6.0).clamp(0., 192.);
        let bass = (zero.sqrt() * 16.18034 - 20.0).min(199.);
        let difference = peak * 0.94543344 - slew;
        let peak_size = (input.peak * 64.0) / (difference.abs() + 6.18034);
        let slew_size = if peak_size > 0.0 {
            (0.1618 / peak_size).sin() * 6.18 + slew.sqrt() * 0.1618
        } else {
            0.0
        };
        let bass_size = (zero * 0.1 * input.peak).sqrt();
        let color = if peak_size > 1.0 {
            [
                (-difference).max(0.) * 0.029,
                difference.max(0.) * 0.012,
                1.,
            ]
        } else if slew > peak {
            [((64. + slew) / 128.).min(1.), 0., 0.]
        } else {
            [0., ((160. - peak) / 160.).max(0.), 0.]
        };
        Self {
            peak,
            peak_size,
            slew,
            slew_size,
            bass,
            bass_size,
            color,
            clip: 0.,
        }
    }
}

/// One immutable column of the sweep.
#[derive(Clone, Copy, Debug, Default)]
pub struct Column {
    /// Left and right signal markers.
    pub dots: [Dots; 2],
    /// Zero-crossing reference.
    pub zero: Beam,
    /// Rectified level reference.
    pub level: Beam,
    /// Rate of change reference.
    pub slew: Beam,
    /// Slowly changing balance color, before RGB clipping.
    pub tone: [f32; 3],
    /// Vertical position of the dark dot in the color strip.
    pub mark: f32,
    /// Intensity of the color strip marker.
    pub opacity: f32,
}

impl Column {
    fn new(frame: Frame) -> Self {
        let [l, r] = frame;
        let dots = frame.map(Dots::new);
        let crossing = ((l.beam_zero.max(r.beam_zero) * 0.5).sqrt() * 6. - 6.).max(0.);
        let zero = (crossing.sqrt() * 20.3 - 20.).max(0.618034);
        let level = l.beam_level.max(r.beam_level);
        let slew = l.departure_slew.max(r.departure_slew);
        let peak = l.peak.max(r.peak);
        Self {
            dots,
            zero: Beam {
                position: zero,
                width: (l.departure_zero.max(r.departure_zero) * (1.618 / zero.sqrt()))
                    .min(dots[0].peak.max(dots[1].peak) * 0.05),
            },
            level: Beam {
                position: level.sqrt() * 205.,
                width: (l.departure_level.max(r.departure_level) * 16.18034)
                    .abs()
                    .sqrt()
                    / (level.abs() + 0.075),
            },
            slew: Beam {
                position: l.beam_slew.max(r.beam_slew).sqrt() * 825.,
                width: (0.001 / (slew * slew).max(0.0001)) * (peak * peak * 4.).min(1.),
            },
            ..Self::default()
        }
    }
}

/// Most recent bar and score values, independent of window size.
#[derive(Clone, Copy, Debug, Default)]
pub struct Balance {
    /// Unscaled blue bar.
    pub peak: f32,
    /// Unscaled red bar.
    pub slew: f32,
    /// Unscaled green bar.
    pub bass: f32,
    /// Strength of the three concurrent balance flashes.
    pub flash: f64,
    /// Cumulative quality used to size the position marker.
    pub progress: f64,
    /// Inverse cumulative score, absent while the denominator is zero.
    pub score: Option<f64>,
    /// Whether progress is holding or increasing on this frame.
    pub rising: bool,
    /// Animation weight for the position marker.
    pub animation: f32,
    /// Fraction used to blend the marker toward gray.
    pub factor: f32,
}

impl Balance {
    /// Meter only shows scores below 1000, truncated to an integer.
    pub fn displayed_score(&self) -> Option<u16> {
        self.score.filter(|s| *s < 1000.).map(|s| s as u16)
    }
}

#[derive(Debug, Default, Clone)]
struct Bins([f32; BINS]);

impl Bins {
    fn add(&mut self, position: f32, weight: f32) {
        // Reflect overshoots around 14. The original accumulates bin 14 but
        // scores only 0..14, with a zero weighting at index zero.
        let index = (position * (0.005 * BINS as f32)) as usize;
        let distance = index.abs_diff(BINS);
        if (1..BINS).contains(&distance) {
            self.0[BINS - distance] += weight;
        }
    }

    fn decay_and_score(&mut self, angle: f32) -> f32 {
        let mut score = 0.;
        for (i, weight) in self.0.iter_mut().enumerate().skip(1) {
            *weight = (*weight - 0.1618034).clamp(0., GOLD);
            let scale = (i as f32 / BINS as f32 * angle).sin().max(0.);
            score += weight.sin() * scale;
        }
        score
    }
}

/// Display-side state. No allocation or drawing is needed to compute a score.
#[derive(Debug, Clone)]
pub struct Scorer {
    peaks: Bins,
    slews: Bins,
    bass: Bins,
    clip: f64,
    output: [f64; 3],
    volume: f64,
    total: f64,
    duration: f64,
    upward: f64,
    upward_duration: f64,
    animation: f32,
    balance: Balance,
}

impl Default for Scorer {
    fn default() -> Self {
        Self {
            peaks: Bins::default(),
            slews: Bins::default(),
            bass: Bins::default(),
            clip: 180.,
            output: [10.; 3],
            volume: 0.,
            total: 0.,
            duration: 32.,
            upward: 0.,
            upward_duration: 32.,
            animation: 32.,
            balance: Balance::default(),
        }
    }
}

impl Scorer {
    /// Last computed bar heights and balance score.
    pub fn balance(&self) -> Balance {
        self.balance
    }

    /// Update the score and construct a complete, paint-ready column.
    pub fn advance(&mut self, frame: Frame) -> Column {
        let mut column = Column::new(frame);
        // Idle computes the color from the previous set of bin scores.
        column.tone = self.tone();
        self.track(&mut column.dots);

        self.volume = (f64::from(frame[0].peak.max(frame[1].peak).sqrt()) + self.volume) * 0.5;
        let peak_score = self.peaks.decay_and_score(FRAC_PI_2);
        let slew_score = self.slews.decay_and_score(FRAC_PI_2);
        let bass_score = self.bass.decay_and_score(PI);
        let slew_scale = (1.85 - self.volume).max(0.);
        self.output[2] += f64::from(peak_score * 1.268);
        self.output[0] += f64::from(slew_score) * slew_scale;
        self.output[1] += f64::from(bass_score * 1.0879);
        let peak = peak_score.powf(GOLD) * 1.268;
        let slew = slew_score.powf(GOLD) * slew_scale as f32;
        let bass = bass_score.powf(GOLD) * 1.0879;

        let a = 1. + f64::from((peak - slew).abs());
        let b = 1. + f64::from((bass - slew).abs());
        let c = 1. + f64::from((peak - bass).abs());
        let difference = (a * b * c).sqrt();
        let line =
            f64::from((column.zero.width * column.level.width * column.slew.width).sqrt() * 0.3);
        column.opacity = (line * (PHI - 1.) / difference).powf(PHI) as f32;
        column.mark = 19. - (peak + slew + bass) * 0.3333;
        self.accumulate(
            [peak, slew, bass],
            line / difference,
            5000. * self.volume / difference,
        );
        column
    }

    fn tone(&mut self) -> [f32; 3] {
        let [r, g, b] = self.output;
        let max = (r + f64::from(1.0e-6_f32)).max(g).max(b);
        let ratio = r.min(g).min(b) / max;
        let damping = (1. - (1. - ratio) * 0.125 * self.volume * self.volume).clamp(0., 1.);
        let [r, g, b] = self.output.map(|v| (v / max).powf(f64::from(GOLD)));
        let cyan = ((1. - r) * (1. - r) * (1. - (g - b) * (g - b)))
            .max(0.)
            .powf(f64::from(GOLD));
        self.output = self.output.map(|v| v * damping);
        [r as f32, (g - cyan) as f32, (b - cyan) as f32]
    }

    fn track(&mut self, dots: &mut [Dots; 2]) {
        // The two clip tests update the *same* state, in left-to-right order.
        let both = dots.iter().all(|d| d.peak > 197.);
        for dot in &mut *dots {
            if dot.peak > 197. {
                dot.clip = 181.9 - self.clip as f32;
                self.clip *= f64::from(0.99_f32);
                if both {
                    self.clip *= f64::from(0.975_f32);
                }
            } else {
                self.clip = 180.;
            }
        }
        let offset = (180. - self.clip) * f64::from(GOLD);
        for d in dots {
            self.peaks
                .add((f64::from(d.peak) - offset) as f32, d.peak_size);
            self.slews.add(d.slew, d.slew_size);
            self.bass.add(d.bass, d.bass_size);
        }
    }

    fn accumulate(&mut self, [peak, slew, bass]: [f32; 3], amount: f64, flash: f64) {
        let power = self.volume * self.volume;
        let duration = power * (PHI - 1.) + (2. - PHI);
        self.duration += duration;
        self.total = (self.total + amount.min(power)).min(self.duration);
        let progress = self.total / self.duration;
        let factor = |fraction: f64| (progress.powf(PHI) * fraction.powf(PHI)).powf(PHI);
        // Meter displays the score before updating the rising-frame fraction.
        let strength = factor(self.upward / self.upward_duration);
        self.upward_duration += duration;
        let rising = progress >= self.balance.progress;
        if rising {
            self.upward += 1.;
        }
        self.balance = Balance {
            peak,
            slew,
            bass,
            flash,
            progress,
            rising,
            score: (strength > 0.)
                .then(|| strength.recip())
                .filter(|x| x.is_finite()),
            animation: self.animation,
            factor: factor(self.upward / self.upward_duration) as f32,
        };
        self.animation = if rising {
            (96. + self.animation) * 0.618
        } else {
            (self.animation - 1.618).max(1.618)
        };
    }
}
