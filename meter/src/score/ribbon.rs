//! Cumulative row weights for the score strip.
use super::Column;

// The original scores a paint at its 1,280-column default. Keep this independent
// of the GPUI viewport so a resize never changes a measurement.
pub(super) const SWEEP: usize = 1280;
const ROWS: usize = 20;

/// The moving histogram at the top of the sweep.
#[derive(Clone, Copy, Debug)]
pub struct RibbonCursor {
    /// Sum of the scored row weights divided by the heaviest row.
    /// Zero before the first measurement. Square this for the uncapped width.
    pub spread: f32,
    /// Black stripe opacities for ribbon rows 1 through 19, top to bottom.
    pub opacity: [f32; ROWS - 1],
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
pub(super) struct Ribbon {
    dots: [RibbonDot; SWEEP],
    bins: [f32; ROWS],
    spread: f32,
    highest: f32,
    cursor: usize,
    wrapped: bool,
}

impl Default for Ribbon {
    fn default() -> Self {
        Self {
            dots: [RibbonDot::default(); SWEEP],
            bins: [1.; ROWS],
            spread: 0.,
            highest: 1.,
            cursor: 0,
            wrapped: false,
        }
    }
}

impl Ribbon {
    pub(super) fn snapshot(&self) -> RibbonCursor {
        // Paint uses the final bins, but normalizes them with the high point
        // captured for the score, before the tail of the sweep was counted.
        RibbonCursor {
            spread: self.spread,
            opacity: std::array::from_fn(|i| (self.bins[i + 1] / self.highest).sin().clamp(0., 1.)),
        }
    }

    pub(super) fn wraps(&self) -> bool {
        self.cursor == SWEEP - 1
    }

    pub(super) fn advance(&mut self, column: &Column) -> f64 {
        let wraps = self.wraps();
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
        // At wrap, the original keeps the previous score and cursor width
        // while still painting the new row weights.
        if !wraps {
            let mut total = 0.;
            self.highest = 1.;
            for &weight in &self.bins[1..] {
                total += weight;
                self.highest = self.highest.max(weight);
            }
            self.spread = total / self.highest;
        }
        // On the first pass every dot ahead of the cursor still has zero weight.
        if self.wrapped {
            for dot in right {
                dot.add(&mut self.bins);
            }
        }
        if wraps {
            self.wrapped = true;
            self.cursor = 0;
        } else {
            self.cursor += 1;
        }
        f64::from(self.spread)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ribbon_counts_old_and_new_dots_before_the_tail() {
        let mut ribbon = Ribbon {
            wrapped: true,
            ..Ribbon::default()
        };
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
        let cursor = ribbon.snapshot();
        assert_eq!(cursor.spread, 22. / 4.);
        assert_eq!(cursor.opacity[1], (7_f32 / 4.).sin());
        // Replay the replacement and count the old dot under the next
        // cursor before adding another dot to row 1.
        assert_eq!(ribbon.advance(&column), f64::from(38_f32 / 13.));
    }

    #[test]
    fn cursor_holds_its_scale_but_repaints_rows_at_wrap() {
        let mut ribbon = Ribbon {
            cursor: SWEEP - 2,
            ..Ribbon::default()
        };
        let column = Column {
            mark: 3.,
            opacity: 1.,
            ..Column::default()
        };
        ribbon.advance(&column);
        assert_eq!(ribbon.snapshot().opacity[2], 1_f32.sin());
        assert!(ribbon.wraps());
        ribbon.advance(&Column::default());
        let cursor = ribbon.snapshot();
        assert_eq!(cursor.spread, 20. / 2.);
        assert_eq!(cursor.opacity[2], (3_f32 / 2.).sin());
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
}
