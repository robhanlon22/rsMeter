//! Read the entire input before touching any output. This lets the analyzer
//! borrow the native f32 planes directly, with no block-size limit or scratch.
use crate::{
    TIME,
    timeline::{Atoms, Clock, Ids},
};
use rs_meter::{Meter, Precision};
use std::{ffi::c_void, ptr, slice};

pub(super) struct Audio {
    pub(super) meter: Meter,
    pub(super) ports: [*mut c_void; TIME + 1],
    clock: Clock,
}

impl Audio {
    pub(super) fn new(rate: f64) -> Option<Self> {
        let mut meter = Meter::default();
        meter.prepare(rate, Precision::Single).ok()?;
        Some(Self {
            meter,
            ports: [ptr::null_mut(); TIME + 1],
            clock: Clock::default(),
        })
    }

    pub(super) fn reset(&mut self) {
        self.meter.reset();
        self.clock = Clock::default();
    }

    pub(super) unsafe fn run(&mut self, frames: usize, ids: Option<Ids>) {
        if frames > isize::MAX as usize / size_of::<f32>() {
            return;
        }
        let [left, right, out_l, out_r, time] = self.ports;
        let inputs = [left.cast::<f32>(), right.cast::<f32>()];
        let outputs = [out_l.cast::<f32>(), out_r.cast::<f32>()];
        {
            let events = ids.and_then(|ids| {
                // SAFETY: A connected port holds a readable sequence for this run.
                unsafe { Atoms::sequence(time, ids.sequence) }.map(|atoms| (ids, atoms))
            });
            let planes = inputs.map(|port| {
                if port.is_null() || frames == 0 {
                    &[][..]
                } else {
                    // SAFETY: Each connected audio input contains frames samples.
                    unsafe { slice::from_raw_parts(port, frames) }
                }
            });
            self.clock.segments(events, frames, |range, transport| {
                if planes.iter().all(|plane| plane.len() == frames) {
                    self.meter
                        .process_planar(transport, planes.map(|plane| &plane[range.clone()]));
                } else {
                    self.meter.process(
                        transport,
                        range.map(|i| planes.map(|p| p.get(i).copied().unwrap_or(0.))),
                    );
                }
            });
        }

        if inputs == outputs {
            return;
        }
        // Hold and stopped transport affect measurement only. Stage each pair
        // before either write so crossed in-place buffers also work.
        for i in 0..frames {
            let pair = inputs.map(|input| {
                if input.is_null() {
                    0.
                } else {
                    // SAFETY: Connected inputs hold frames samples, i < frames.
                    unsafe { input.add(i).read() }
                }
            });
            for (output, sample) in outputs.into_iter().zip(pair) {
                if !output.is_null() {
                    // SAFETY: Connected outputs hold frames writable samples.
                    unsafe { output.add(i).write(sample) };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
