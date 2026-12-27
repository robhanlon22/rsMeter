//! AirwindowsUI's three dot clouds, beam geometry, and running balance score.
//! Advance exactly once for each measurement. Repainting is read-only.

mod column;
mod ribbon;

use crate::Frame;
pub use column::{Beam, Column, Dots};
use ribbon::Ribbon;
pub use ribbon::RibbonCursor;
use std::f32::consts::{FRAC_PI_2, PI};

// Meter mixes single and double precision throughout the score calculation.
const PHI: f64 = 1.618033988749894;
const GOLD: f32 = PHI as f32;
const BINS: usize = 14;

/// Snapshot of the three bars, cursor animation, and running score.
///
/// The values describe one scored window, independent of the viewport.
/// The bars use peak, slew, bass order. The plot places bass at the top.
#[derive(Clone, Copy, Debug, Default)]
pub struct Balance {
    /// Unscaled blue bar.
    pub peak: f32,
    /// Unscaled red bar.
    pub slew: f32,
    /// Unscaled green bar.
    pub bass: f32,
    /// Half-widths of the moving bars, in `[peak, slew, bass]` order.
    pub widths: [f32; 3],
    /// Strength of the three concurrent balance flashes.
    pub flash: f64,
    /// Accumulated contribution divided by weighted duration.
    pub progress: f64,
    /// Rise-limited progress used to decide whether energy is building.
    pub rise_progress: f64,
    /// Running, unitless score weighted by the spread of ribbon dots.
    /// `None` until the scorer can compute a finite result. Large finite
    /// values can be present even while the display shows a dash.
    pub score: Option<f64>,
    /// Whether progress is holding or increasing on this frame.
    pub rising: bool,
    /// Animation weight for the position marker.
    pub animation: f32,
    /// Fraction used to blend the marker toward gray.
    pub factor: f32,
}

impl Balance {
    /// Return the integer part of a score below 1,000. Return `None` for
    /// a missing score or a value of 1,000 or more.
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

/// Display-side state for one continuous sequence of stereo windows.
///
/// Start with [`Scorer::default`] and call [`Self::advance`] in measurement
/// order. Start a fresh scorer when [`crate::Reader::drain`] signals a gap.
/// The fixed 1,280-column scoring cycle is independent of the visible
/// sweep. Scoring requires neither allocation nor a graphics context.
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
            animation: 32.,
            balance: Balance::default(),
        }
    }
}

impl Scorer {
    /// Read the last result without advancing the score. Before the first
    /// frame this returns [`Balance::default`], with no score.
    pub fn balance(&self) -> Balance {
        self.balance
    }

    /// Read the width and stripe data for the current ribbon cursor.
    /// Call once per repaint, independently of the measurement rate.
    pub fn ribbon_cursor(&self) -> RibbonCursor {
        self.ribbon.snapshot()
    }

    /// Consume one [`Frame`] and return the geometry for that column.
    ///
    /// Call once per completed window. Cache the column for repaints.
    /// At the end of each scoring cycle the bars and numeric score hold
    /// for one frame while the ribbon and cursor animation advance.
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
        if self.ribbon.wraps() {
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
        self.total += amount;
        let progress = self.total / self.duration;
        // Take drops at once, but limit increases in proportion to squared
        // smoothed volume. The score itself uses the unrestricted ratio.
        let previous = self.balance.rise_progress;
        let rise_progress = if progress < previous {
            progress
        } else {
            previous + (progress - previous).min(self.volume * self.volume * 0.00618033988749894)
        };
        let rising = rise_progress >= previous;
        if rising {
            self.upward += 1.;
        }
        let factor = (progress.powf(PHI) * (self.upward / self.duration).powf(PHI)).powf(PHI);
        let score = if factor > 0. {
            let value = (6.18033988749894 / factor) / spread;
            value.is_finite().then_some(value.max(1.45))
        } else {
            None
        };
        self.balance = Balance {
            peak,
            slew,
            bass,
            widths: [column.level.width, column.slew.width, column.zero.width],
            flash,
            progress,
            rise_progress,
            rising,
            score,
            animation: self.animate(rising),
            factor: factor as f32,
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
    use crate::Reading;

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
    fn rising_counter_uses_current_window_and_saturates_score_at_one_point_four_five() {
        let mut scorer = Scorer {
            volume: 1.,
            ..Scorer::default()
        };
        let column = Column::new(Frame::default());
        // The upstream no longer caps the cumulative contribution at duration.
        scorer.accumulate(&column, [0.; 3], 66., 0.);
        let balance = scorer.balance();
        assert_eq!(balance.progress, 2.);
        assert_eq!(balance.rise_progress, 0.00618033988749894);
        let strength = (2_f64.powf(PHI) * (1_f64 / 33.).powf(PHI)).powf(PHI);
        let expected = 6.18033988749894 / strength / 19.;
        assert!((balance.score.expect("first score") - expected).abs() < 1e-10);
        for _ in 0..64 {
            scorer.accumulate(&column, [0.; 3], 100., 0.);
        }
        assert_eq!(scorer.balance().score, Some(1.45));
        assert_eq!(scorer.balance().displayed_score(), Some(1));
    }

    #[test]
    fn rise_progress_falls_immediately_when_contribution_drops() {
        let mut scorer = Scorer {
            volume: 1.,
            ..Scorer::default()
        };
        let column = Column::new(Frame::default());
        scorer.accumulate(&column, [0.; 3], 0.1, 0.);
        assert_eq!(scorer.balance().rise_progress, 0.1 / 33.);
        assert!(scorer.balance().rising);
        scorer.accumulate(&column, [0.; 3], 0., 0.);
        assert_eq!(scorer.balance().rise_progress, 0.1 / 34.);
        assert!(!scorer.balance().rising);
    }

    #[test]
    fn scoring_is_allocation_free_through_wrap() {
        let mut scorer = Scorer::default();
        let counts = allocation_counter::measure(|| {
            for _ in 0..=ribbon::SWEEP {
                scorer.advance(Frame::default());
            }
        });
        assert_eq!(counts.count_total, 0);
        assert!(scorer.balance().displayed_score().is_none());
    }
}
