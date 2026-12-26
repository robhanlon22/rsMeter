//! Per-editor replay. The cursor, scored columns and position advance together.
//! Resizing and repainting only borrow the result.
use rs_meter::{Balance, Column, HISTORY, Monitor, Reader, Scorer};
use std::collections::VecDeque;

/// Replay and score the retained windows independently for each open meter.
#[derive(Debug)]
pub struct Sweep {
    reader: Reader,
    scorer: Scorer,
    pub(super) columns: VecDeque<Column>,
    pub(super) sequence: u64,
}

impl Sweep {
    /// Replay the available history before the first paint.
    pub fn new(monitor: &Monitor) -> Self {
        let mut sweep = Self {
            reader: monitor.reader(),
            scorer: Scorer::default(),
            columns: VecDeque::with_capacity(HISTORY),
            sequence: 0,
        };
        sweep.drain();
        sweep
    }

    /// Number of windows scored since the last clear or overrun.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Latest ribbon color for the compact view and scale indicators.
    pub fn tone(&self) -> Option<[f32; 3]> {
        self.columns.back().map(|column| column.tone)
    }

    /// Most recent score, bar lengths and flash values.
    pub fn balance(&self) -> Balance {
        self.scorer.balance()
    }

    /// Advance the sweep on the display thread. Returns whether a repaint is needed.
    pub fn drain(&mut self) -> bool {
        let mut changed = false;
        self.reader.drain(|sample| {
            changed = true;
            if let Some(frame) = sample {
                if self.columns.len() == HISTORY {
                    self.columns.pop_front();
                }
                self.columns.push_back(self.scorer.advance(frame));
                self.sequence += 1;
            } else {
                self.scorer = Scorer::default();
                self.sequence = 0;
                self.columns.clear();
            }
        });
        changed
    }
}
