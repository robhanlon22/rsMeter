//! One writer per plug-in, independent cursors for each editor. A slow or closed
//! editor can never apply backpressure to the audio thread.

use crate::{Analyzer, Frame, InvalidRate, Precision, Reading};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

// Like the original plot, retain up to 5,150 complete windows (about 220 s).
/// Maximum retained observation windows per instance.
pub const HISTORY: usize = 5150;

/// Transport information valid for the current slice of audio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Transport {
    /// The host supplies no useful time information. Measure continuously.
    #[default]
    Free,
    /// Host playback is running.
    Playing,
    /// The host reports a stopped playhead after time zero.
    Stopped,
}

#[derive(Default)]
struct Slot {
    sequence: AtomicU64,
    // One atomic per measurement. The low half holds the left f32 bits and
    // the high half holds the right, independent of the host byte order.
    readings: [AtomicU64; 9],
}

impl Slot {
    // The sole writer marks a slot invalid while replacing it. Sequentially
    // consistent operations give the two checks and all words a single order.
    // This cost is paid about 23 times per second, never per input sample.
    fn publish(&self, sequence: u64, frame: Frame) {
        self.sequence.store(0, Ordering::SeqCst);
        let [left, right] = frame.map(|v| {
            [
                v.peak,
                v.slew,
                v.zero,
                v.beam_slew,
                v.beam_level,
                v.beam_zero,
                v.departure_slew,
                v.departure_level,
                v.departure_zero,
            ]
        });
        for ((word, l), r) in self.readings.iter().zip(left).zip(right) {
            let pair = u64::from(l.to_bits()) | (u64::from(r.to_bits()) << u32::BITS);
            word.store(pair, Ordering::SeqCst);
        }
        self.sequence.store(sequence, Ordering::SeqCst);
    }

    fn read(&self, sequence: u64) -> Option<Frame> {
        if self.sequence.load(Ordering::SeqCst) != sequence {
            return None;
        }
        let pairs = self
            .readings
            .each_ref()
            .map(|word| word.load(Ordering::SeqCst));
        if self.sequence.load(Ordering::SeqCst) != sequence {
            return None;
        }
        Some([0, u32::BITS].map(|shift| {
            let [
                peak,
                slew,
                zero,
                beam_slew,
                beam_level,
                beam_zero,
                departure_slew,
                departure_level,
                departure_zero,
            ] = pairs.map(|pair| f32::from_bits((pair >> shift) as u32));
            Reading {
                peak,
                slew,
                zero,
                beam_slew,
                beam_level,
                beam_zero,
                departure_slew,
                departure_level,
                departure_zero,
            }
        }))
    }
}

struct History {
    slots: Box<[Slot]>,
    end: AtomicU64,
    cleared: AtomicU64,
    inverse: AtomicBool,
    stopped: AtomicBool,
    rate: AtomicU32,
}

impl History {
    fn slot(&self, sequence: u64) -> &Slot {
        &self.slots[(sequence % HISTORY as u64) as usize]
    }
}

/// The unique writer and all audio-thread state. Construct before playback.
pub struct Meter {
    analyzer: Analyzer,
    history: Arc<History>,
    sequence: u64,
}

impl std::fmt::Debug for Meter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Meter")
            .field("analyzer", &self.analyzer)
            .field("sequence", &self.sequence)
            .finish_non_exhaustive()
    }
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            analyzer: Analyzer::new(44100., Precision::Single)
                .expect("44.1 kHz is a supported rate"),
            history: Arc::new(History {
                slots: (0..HISTORY).map(|_| Slot::default()).collect(),
                end: AtomicU64::new(0),
                cleared: AtomicU64::new(0),
                inverse: AtomicBool::new(false),
                stopped: AtomicBool::new(false),
                rate: AtomicU32::new(44100),
            }),
            sequence: 0,
        }
    }
}

impl Meter {
    /// Configure before processing. Previous sample-rate data is discarded.
    ///
    /// # Errors
    /// Returns [`InvalidRate`] for unsupported rates, leaving the current configuration intact.
    pub fn prepare(&mut self, rate: f64, precision: Precision) -> Result<(), InvalidRate> {
        self.analyzer = Analyzer::new(rate, precision)?;
        self.history
            .rate
            .store(rate.round() as u32, Ordering::Relaxed);
        self.history.cleared.store(self.sequence, Ordering::Release);
        Ok(())
    }

    /// Switch input precision without losing a partial window or the sweep.
    /// CLAP chooses precision at process time, after activation.
    #[inline]
    pub fn set_precision(&mut self, precision: Precision) {
        self.analyzer.set_precision(precision);
    }

    /// Reset without allocating, including when called from the audio thread.
    pub fn reset(&mut self) {
        self.analyzer.reset();
        self.history.cleared.store(self.sequence, Ordering::Release);
    }

    /// Obtain the shared read side for one or more editors.
    pub fn monitor(&self) -> Monitor {
        Monitor(Arc::clone(&self.history))
    }

    /// Observe the common prefix of two planar channels without interleaving them.
    #[inline]
    pub fn process_planar<T: Copy + Into<f64>>(
        &mut self,
        transport: Transport,
        [left, right]: [&[T]; 2],
    ) {
        self.process(transport, left.iter().zip(right).map(|(&l, &r)| [l, r]));
    }

    /// Inspect a block of stereo pairs. The caller owns pass-through, including
    /// during a pause. Host transport and the click switch are read once per block.
    #[inline]
    pub fn process<T: Into<f64>>(
        &mut self,
        transport: Transport,
        samples: impl IntoIterator<Item = [T; 2]>,
    ) {
        let stopped = transport == Transport::Stopped;
        self.history.stopped.store(stopped, Ordering::Relaxed);
        if stopped != self.history.inverse.load(Ordering::Relaxed) {
            return;
        }
        for input in samples {
            if let Some(frame) = self.analyzer.push(input.map(Into::into)) {
                self.sequence += 1;
                self.history
                    .slot(self.sequence)
                    .publish(self.sequence, frame);
                self.history.end.store(self.sequence, Ordering::Release);
            }
        }
    }
}

/// Shared editor-side access. Cloning the handle never clones the audio history.
#[derive(Clone)]
pub struct Monitor(Arc<History>);

impl std::fmt::Debug for Monitor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Monitor")
            .field("rate", &self.rate())
            .field("paused", &self.paused())
            .finish_non_exhaustive()
    }
}

impl Monitor {
    /// Open an independent cursor at the beginning of the retained measurements.
    pub fn reader(&self) -> Reader {
        Reader {
            monitor: self.clone(),
            position: 0,
            cleared: 0,
        }
    }

    /// Rounded nominal sample rate, in hertz.
    pub fn rate(&self) -> u32 {
        self.0.rate.load(Ordering::Relaxed)
    }

    /// Whether measurement is currently paused.
    pub fn paused(&self) -> bool {
        self.0.stopped.load(Ordering::Relaxed) != self.inverted()
    }

    /// Whether measurement follows the inverse of the DAW transport.
    pub fn inverted(&self) -> bool {
        self.0.inverse.load(Ordering::Relaxed)
    }

    /// Toggle the click switch. With a free-running source this toggles hold.
    pub fn toggle(&self) {
        self.0.inverse.fetch_xor(true, Ordering::Relaxed);
    }

    /// Discard all completed measurements, even for editors that open later.
    /// An in-flight window and its filter state stay on the audio thread.
    pub fn clear(&self) {
        let end = self.0.end.load(Ordering::Acquire);
        self.0.cleared.fetch_max(end, Ordering::Release);
    }

    /// Return to following playback.
    pub fn follow(&self) {
        self.0.inverse.store(false, Ordering::Relaxed);
    }
}

/// Non-blocking cursor into the retained audio windows.
#[derive(Debug)]
pub struct Reader {
    monitor: Monitor,
    position: u64,
    cleared: u64,
}

impl Reader {
    /// Consume one snapshot of the backlog, oldest first. The callback receives
    /// `None` on a host reset or overrun so that it can reset score and plot together.
    pub fn drain(&mut self, mut accept: impl FnMut(Option<Frame>)) {
        let history = &self.monitor.0;
        let end = history.end.load(Ordering::Acquire);
        let cleared = history.cleared.load(Ordering::Acquire);
        let start = cleared.max(end.saturating_sub(HISTORY as u64));
        if self.cleared != cleared || self.position < start {
            self.cleared = cleared;
            self.position = self.position.max(start);
            accept(None);
        }
        while self.position < end {
            let next = self.position + 1;
            let Some(frame) = history.slot(next).read(next) else {
                // Overwritten during this read. Reconcile with the next snapshot.
                break;
            };
            accept(Some(frame));
            self.position = next;
        }
    }
}
