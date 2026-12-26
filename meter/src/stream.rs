//! One writer per plug-in, independent cursors for each editor. A slow or closed
//! editor can never apply backpressure to the audio thread.

use crate::{Analyzer, Frame, InvalidRate, Precision, Reading};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

// Like the original plot, retain up to 5,150 complete windows (about 220 s).
/// Maximum number of completed stereo windows retained per instance.
/// At 48 kHz this is about 220 seconds of measurements.
pub const HISTORY: usize = 5150;

/// Playback state for one call to [`Meter::process`] or [`Meter::process_planar`].
///
/// Split the block at each host transport event. Use [`Self::Free`] if the
/// host supplies no time or reports a stop at the start of the project.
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

/// Single audio-side writer with bounded history for independent readers.
///
/// [`Meter::default`] allocates [`HISTORY`] slots and starts at 44.1 kHz
/// with [`Precision::Single`]. Call [`Self::prepare`] before processing your
/// source. The writer never waits for an editor. Readers receive completed
/// [`Frame`] values, so the caller can reuse the audio buffers immediately.
///
/// # Feed planar blocks and replay a sweep
///
/// Four blocks of 512 stereo pairs at 48 kHz produce one column. A real
/// host feeds the meter in its audio callback and drains the reader on
/// the display thread. Each view keeps its own reader and scorer.
///
/// ```
/// use rs_meter::{Meter, Precision, Scorer, Transport};
///
/// let mut meter = Meter::default();
/// meter.prepare(48_000.0, Precision::Single)?;
/// let mut reader = meter.monitor().reader();
///
/// let left = [0.25_f32; 512];
/// let right = [-1.0_f32; 512];
/// for _ in 0..4 {
///     meter.process_planar(Transport::Playing, [&left, &right]);
/// }
///
/// let mut scorer = Scorer::default();
/// let mut columns = Vec::new();
/// reader.drain(|event| match event {
///     Some(frame) => columns.push(scorer.advance(frame)),
///     None => {
///         columns.clear();
///         scorer = Scorer::default();
///     }
/// });
/// assert_eq!(columns.len(), 1);
/// assert_eq!(columns[0].dots[0].peak, 100.0);
/// # Ok::<(), rs_meter::InvalidRate>(())
/// ```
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
    /// Start a new analyzer at `rate` Hz and discard retained measurements.
    /// Existing monitors stay connected and keep the manual transport override.
    /// Use [`Self::set_precision`] to change precision without clearing history.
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

    /// Clear the partial window, followers, and completed frames without
    /// allocating. Keep the configuration and manual transport override.
    /// Use [`Monitor::clear`] for a display-only reset.
    pub fn reset(&mut self) {
        self.analyzer.reset();
        self.history.cleared.store(self.sequence, Ordering::Release);
    }

    /// Share this writer’s history and transport controls with one or more views.
    pub fn monitor(&self) -> Monitor {
        Monitor(Arc::clone(&self.history))
    }

    /// Observe matching pairs from separate left and right slices.
    ///
    /// If the lengths differ, ignore the extra samples on the longer side.
    /// Select [`Precision`] explicitly. The sample type alone does not change it.
    /// See [`Self::process`] for transport and pass-through responsibilities.
    #[inline]
    pub fn process_planar<T: Copy + Into<f64>>(
        &mut self,
        transport: Transport,
        [left, right]: [&[T]; 2],
    ) {
        self.process(transport, left.iter().zip(right).map(|(&l, &r)| [l, r]));
    }

    /// Observe an iterator of `[left, right]` pairs under one transport state.
    ///
    /// A hold leaves the partial window intact and returns before consuming
    /// the iterator. Keep pass-through separate from iteration so audio
    /// continues during a hold. Transport and the manual override are
    /// sampled once per call.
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

/// Editor-side access to shared history, rate, and transport controls.
///
/// Cloning the handle shares the same data. Open a separate [`Reader`] for
/// each view. The last frames remain readable after the writer is dropped.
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

    /// Nominal sample rate rounded to whole hertz for display.
    /// The analyzer uses the original rate, including any fractional part.
    pub fn rate(&self) -> u32 {
        self.0.rate.load(Ordering::Relaxed)
    }

    /// Whether the last reported transport state and current override pause measurement.
    pub fn paused(&self) -> bool {
        self.0.stopped.load(Ordering::Relaxed) != self.inverted()
    }

    /// Whether measurement follows the inverse of the DAW transport.
    pub fn inverted(&self) -> bool {
        self.0.inverse.load(Ordering::Relaxed)
    }

    /// Invert the transport rule for all views of this meter.
    /// A free-running or playing source pauses. A stopped source resumes.
    /// A second toggle restores the original rule.
    pub fn toggle(&self) {
        self.0.inverse.fetch_xor(true, Ordering::Relaxed);
    }

    /// Discard completed measurements for every reader, including future views.
    /// Preserve the in-flight window, filter state, and transport override.
    /// The desktop Reset control combines this with [`Self::follow`].
    pub fn clear(&self) {
        let end = self.0.end.load(Ordering::Acquire);
        self.0.cleared.fetch_max(end, Ordering::Release);
    }

    /// Remove the manual override. A stopped playhead past the start still pauses analysis.
    pub fn follow(&self) {
        self.0.inverse.store(false, Ordering::Relaxed);
    }
}

/// Independent, non-blocking cursor created by [`Monitor::reader`].
///
/// Keep a cursor between updates. Opening a new one replays up to [`HISTORY`]
/// windows from the oldest retained measurement.
#[derive(Debug)]
pub struct Reader {
    monitor: Monitor,
    position: u64,
    cleared: u64,
}

impl Reader {
    /// Deliver pending frames in chronological order up to one snapshot of
    /// the writer’s position. An empty, unchanged history makes no calls.
    ///
    /// `Some(frame)` advances the display by one window. `None` means the
    /// history was cleared or older frames were overwritten. Reset the score
    /// and plot together, then keep accepting frames in the same call.
    /// See the [block example](Meter#feed-planar-blocks-and-replay-a-sweep).
    ///
    /// If a slot changes mid-read, this call stops. The next drain reconciles
    /// the cursor with the retained history.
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
