//! AirwindowsUI's three dot clouds, beam geometry, and running balance score.
//! Advance exactly once for each measurement. Repainting is read-only.

use crate::{Frame, Reading};
use std::f32::consts::{FRAC_PI_2, PI};

// Meter mixes single and double precision throughout the score calculation.
const PHI: f64 = 1.618033988749894;
const GOLD: f32 = PHI as f32;
const BINS: usize = 14;
// The original scores a paint at its 1,280-column default. Keep this independent
// of the GPUI viewport so a resize never changes a measurement.
const SWEEP: usize = 1280;
const ROWS: usize = 20;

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
        // Silence or an underflowed dot must not pass an infinite phase to sin.
        let (peak_size, slew_size) = if peak_size > 0.1618 / f32::MAX {
            (
                peak_size,
                (0.1618 / peak_size).sin() * 6.18 + slew.sqrt() * 0.1618,
            )
        } else {
            (0., 0.)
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
    /// Half-widths of the moving peak, slew and bass bars.
    pub widths: [f32; 3],
    /// Strength of the three concurrent balance flashes.
    pub flash: f64,
    /// Cumulative quality used to size the position marker.
    pub progress: f64,
    /// Cumulative score weighted by the spread of ribbon dots.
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

#[derive(Clone, Copy, Debug, Default)]
struct RibbonDot {
    row: u8,
    weight: f32,
}

impl RibbonDot {
    fn add(self, bins: &mut [f32; ROWS]) {
        // Rows 0 and 20 do not participate in Meter's divisor.
        if let Some(bin) = bins.get_mut(usize::from(self.row)) {
            *bin += self.weight;
        }
    }
}

/// Reproduce the reference paint's accumulation order once per audio window.
/// Replacing the individual f32 additions with a sum per row changes the score.
#[derive(Debug, Clone)]
struct Ribbon {
    dots: [RibbonDot; SWEEP],
    bins: [f32; ROWS],
    cursor: usize,
}

impl Default for Ribbon {
    fn default() -> Self {
        Self {
            dots: [RibbonDot::default(); SWEEP],
            bins: [1.; ROWS],
            cursor: 0,
        }
    }
}

impl Ribbon {
    fn advance(&mut self, column: &Column) -> f64 {
        // Count the old dot under the cursor before replacing it. The rest
        // of the sweep contributes only after the score for this window.
        let (left, right) = self.dots.split_at_mut(self.cursor + 1);
        for dot in left.iter() {
            dot.add(&mut self.bins);
        }
        let dot = RibbonDot {
            row: column.mark as u8,
            weight: column.opacity,
        };
        left[self.cursor] = dot;
        dot.add(&mut self.bins);
        let mut total = 0.;
        let mut highest = 1_f32;
        for &weight in &self.bins[1..] {
            total += weight;
            highest = highest.max(weight);
        }
        for dot in right {
            dot.add(&mut self.bins);
        }
        self.cursor = (self.cursor + 1) % SWEEP;
        f64::from(total / highest)
    }
}

/// Display-side state. No allocation or drawing is needed to compute a score.
#[derive(Debug, Clone)]
pub struct Scorer {
    peaks: Bins,
    slews: Bins,
    bass: Bins,
    ribbon: Ribbon,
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
            ribbon: Ribbon::default(),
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

        let peak_score = self.peaks.decay_and_score(FRAC_PI_2);
        let slew_score = self.slews.decay_and_score(FRAC_PI_2);
        let bass_score = self.bass.decay_and_score(PI);
        // Meter increments dataPosition before painting. At wrap the zero
        // position has no preceding column, so the bars and score hold once.
        if self.ribbon.cursor == SWEEP - 1 {
            self.ribbon.advance(&column);
            self.balance.animation = self.animate(self.balance.rising);
            return column;
        }
        self.volume = (f64::from(frame[0].peak.max(frame[1].peak).sqrt()) + self.volume) * 0.5;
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
            &column,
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
            // The first silent window can have a nonzero slew from the last
            // sample. Meter's sin(infinity) then makes fmin select its upper
            // bound. Saturate the bin at decay without emitting a NaN dot.
            let weight = if d.peak_size == 0. {
                f32::INFINITY
            } else {
                d.slew_size
            };
            self.slews.add(d.slew, weight);
            self.bass.add(d.bass, d.bass_size);
        }
    }

    fn accumulate(
        &mut self,
        column: &Column,
        [peak, slew, bass]: [f32; 3],
        amount: f64,
        flash: f64,
    ) {
        let spread = self.ribbon.advance(column);
        let duration = self.volume * 0.5 + 0.5;
        self.duration += duration;
        self.total = (self.total + amount).min(self.duration);
        let progress = self.total / self.duration;
        let factor = |fraction: f64| (progress.powf(PHI) * fraction.powf(PHI)).powf(PHI);
        // Meter displays the score before updating the rising-frame fraction.
        let strength = factor(self.upward / self.upward_duration);
        let score = if strength > 0. {
            let value = (6.18033988749894 / strength) / spread;
            value.is_finite().then_some(value)
        } else {
            None
        };
        self.upward_duration += duration;
        let rising = progress >= self.balance.progress;
        if rising {
            self.upward += 1.;
        }
        self.balance = Balance {
            peak,
            slew,
            bass,
            widths: [column.level.width, column.slew.width, column.zero.width],
            flash,
            progress,
            rising,
            score,
            animation: self.animate(rising),
            factor: factor(self.upward / self.upward_duration) as f32,
        };
    }

    fn animate(&mut self, rising: bool) -> f32 {
        let current = self.animation;
        self.animation = if rising {
            (64. + self.animation) * 0.618
        } else {
            (self.animation - 1.618).max(1.618)
        };
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ribbon_counts_old_and_new_dots_before_the_tail() {
        let mut ribbon = Ribbon::default();
        ribbon.dots[0] = RibbonDot { row: 1, weight: 1. };
        ribbon.dots[1] = RibbonDot { row: 2, weight: 6. };
        let column = Column {
            mark: 1.75,
            opacity: 2.,
            ..Column::default()
        };
        // Nineteen rows start at one. The old dot and its replacement
        // both land in row 1. Row 2 still has its initial weight here.
        assert_eq!(ribbon.advance(&column), 22. / 4.);
        assert_eq!(ribbon.bins[2], 7.);
        // Replay the replacement and count the old dot under the next
        // cursor before adding another dot to row 1.
        assert_eq!(ribbon.advance(&column), f64::from(38_f32 / 13.));
    }

    #[test]
    fn ribbon_ignores_both_outside_rows() {
        let mut ribbon = Ribbon::default();
        for mark in [-1., 0.99, 20., 21.] {
            let column = Column {
                mark,
                opacity: 10.,
                ..Column::default()
            };
            assert_eq!(ribbon.advance(&column), 19.);
        }
    }

    #[test]
    fn a_step_to_silence_saturates_only_the_corresponding_slew_bin() {
        for peak in [0., f32::from_bits(1)] {
            let mut scorer = Scorer::default();
            let input = Reading {
                peak,
                slew: 0.0234375,
                ..Reading::default()
            };
            let column = scorer.advance([input; 2]);
            assert_eq!(column.dots[0].slew_size, 0.);
            assert_eq!(scorer.slews.0[3], GOLD);
            assert_eq!(scorer.slews.0.iter().sum::<f32>(), GOLD);
            scorer.advance(Frame::default());
            assert_eq!(scorer.slews.0[3], GOLD - 0.1618034);
        }
    }

    #[test]
    fn scoring_is_allocation_free_through_wrap() {
        let mut scorer = Scorer::default();
        let counts = allocation_counter::measure(|| {
            for _ in 0..=SWEEP {
                scorer.advance(Frame::default());
            }
        });
        assert_eq!(counts.count_total, 0);
        assert_eq!(scorer.ribbon.cursor, 1);
        assert!(scorer.balance().displayed_score().is_none());
    }
}
