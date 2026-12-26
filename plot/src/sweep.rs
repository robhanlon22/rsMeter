//! Per-editor replay. The cursor, scored columns and position advance together.
//! Resizing and repainting only borrow the result.
use rs_meter::{Balance, Column, HISTORY, Monitor, Reader, Scorer};
use std::collections::VecDeque;

/// Replay and score the retained windows independently for each open meter.
#[derive(Debug)]
pub struct Sweep {
    reader: Reader,
    pub(super) scorer: Scorer,
    pub(super) columns: VecDeque<Column>,
    pub(super) sequence: u64,
}

impl Sweep {
    /// Allocate space for [`HISTORY`] columns and replay retained measurements
    /// before the first paint. Construct the sweep on the display thread.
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

    /// Number of windows scored since this sweep opened or last restarted.
    /// This count can exceed the number of columns still retained.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Latest ribbon color before display clipping, or `None` for an empty plot.
    pub fn tone(&self) -> Option<[f32; 3]> {
        self.columns.back().map(|column| column.tone)
    }

    /// Most recent score, bar lengths and flash values.
    pub fn balance(&self) -> Balance {
        self.scorer.balance()
    }

    /// Replay new measurements on the display thread. A gap or clear restarts
    /// the plot and scorer together. Return `true` if the sweep changed.
    /// A resize can require repainting even when this returns `false`.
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
