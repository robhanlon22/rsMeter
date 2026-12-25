//! Per-editor replay. The cursor, scored columns and position advance together.
//! Resizing and repainting only borrow the result.
use rs_meter::{Balance, Column, HISTORY, Monitor, Reader, Scorer};
use std::collections::VecDeque;

#[derive(Debug)]
pub(super) struct Sweep {
    reader: Reader,
    scorer: Scorer,
    pub(super) columns: VecDeque<Column>,
    pub(super) sequence: u64,
}

impl Sweep {
    pub(super) fn new(monitor: &Monitor) -> Self {
        let mut sweep = Self {
            reader: monitor.reader(),
            scorer: Scorer::default(),
            columns: VecDeque::with_capacity(HISTORY),
            sequence: 0,
        };
        sweep.drain();
        sweep
    }

    pub(super) fn balance(&self) -> Balance {
        self.scorer.balance()
    }

    pub(super) fn drain(&mut self) -> bool {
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
