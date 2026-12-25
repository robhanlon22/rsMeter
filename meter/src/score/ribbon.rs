//! Cumulative row weights for the score strip.
use super::Column;

// The original scores a paint at its 1,280-column default. Keep this independent
// of the GPUI viewport so a resize never changes a measurement.
pub(super) const SWEEP: usize = 1280;
const ROWS: usize = 20;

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
    cursor: usize,
    wrapped: bool,
}

impl Default for Ribbon {
    fn default() -> Self {
        Self {
            dots: [RibbonDot::default(); SWEEP],
            bins: [1.; ROWS],
            cursor: 0,
            wrapped: false,
        }
    }
}

impl Ribbon {
    pub(super) fn wraps(&self) -> bool {
        self.cursor == SWEEP - 1
    }

    pub(super) fn advance(&mut self, column: &Column) -> f64 {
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
        // On the first pass every dot ahead of the cursor still has zero weight.
        if self.wrapped {
            for dot in right {
                dot.add(&mut self.bins);
            }
        }
        if self.wraps() {
            self.wrapped = true;
            self.cursor = 0;
        } else {
            self.cursor += 1;
        }
        f64::from(total / highest)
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
}
