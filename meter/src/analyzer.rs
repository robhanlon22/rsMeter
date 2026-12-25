//! Signal path from PluginProcessor.cpp. Keep operation order through the f32
//! message boundary, including the differing coefficients in the two overloads.

use std::fmt;

/// Precision negotiated by the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// Meter's 32-bit input path.
    Single,
    /// Meter's 64-bit input path, with a faster slew follower.
    Double,
}

/// Both channels from one completed observation window, left first.
pub type Frame = [Reading; 2];

/// A channel's nine original audio-to-editor values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// Square root of the maximum absolute sample.
    pub peak: f32,
    /// Maximum absolute first difference, scaled to the host rate.
    pub slew: f32,
    /// Longest run between sign changes in 44.1 kHz sample units.
    pub zero: f32,
    /// Slowly tracked slew.
    pub beam_slew: f32,
    /// Smoothed rectified level (called RMS in the original).
    pub beam_level: f32,
    /// Smoothed last completed zero-crossing interval.
    pub beam_zero: f32,
    /// Short-term difference from the slew follower.
    pub departure_slew: f32,
    /// Short-term difference between held peak and level follower.
    pub departure_level: f32,
    /// Smoothed absolute deviation in zero-crossing intervals.
    pub departure_zero: f32,
}

#[derive(Clone, Copy, Debug)]
struct Timing {
    rate: f64,
    precision: Precision,
    samples: u32,
    crossing: f64,
    position: f64,
    slew_position: f64,
    weight: f64,
}

impl Timing {
    fn new(rate: f64, precision: Precision) -> Self {
        let (slew, weight) = match precision {
            Precision::Single => (1.0, 161.8),
            Precision::Double => (1.618, f64::from(161.8_f32)),
        };
        Self {
            rate,
            precision,
            // The original increments first, then tests >, including at exact integers.
            samples: ((1881.0 / 44100.0) * rate) as u32 + 1,
            crossing: (1.0 / rate) * 44100.0,
            position: 1.0 / rate,
            slew_position: slew / rate,
            weight: weight / rate,
        }
    }
}

/// Host sample rate outside the supported range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRate;

impl fmt::Display for InvalidRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a sample rate between 1 and 1536 kHz")
    }
}

impl std::error::Error for InvalidRate {}

#[derive(Clone, Debug, Default)]
struct Channel {
    previous: f64,
    positive: bool,
    since_crossing: f64,
    held_zero: f64,
    held_peak: f64,
    peak: f64,
    slew: f64,
    longest: f64,
    beam_slew: f64,
    beam_level: f64,
    beam_zero: f64,
    departure_slew: f64,
    departure_level: f64,
    departure_zero: f64,
}

fn follow(state: &mut f64, input: f64, amount: f64) {
    *state = *state * (1.0 - amount) + input * amount;
    // A long fade into silence must not leave subnormal filter state in a host
    // which doesn't flush denormals. This is far below the f32 message floor.
    if state.abs() < 1.0e-200 {
        *state = 0.0;
    }
}

impl Channel {
    #[inline]
    fn observe(&mut self, input: f64, timing: Timing) {
        // Only sanitize the measurement tap. The host's actual audio is untouched.
        let sample = if input.is_finite() {
            input.clamp(-1.0e6, 1.0e6)
        } else {
            0.0
        };
        let slew = ((sample - self.previous).abs() / 32000.0) * timing.rate;
        self.previous = sample;
        self.slew = self.slew.max(slew);
        follow(&mut self.beam_slew, slew, timing.slew_position);
        follow(
            &mut self.departure_slew,
            self.beam_slew - slew,
            timing.weight,
        );

        self.peak = self.peak.max(sample.abs());
        follow(&mut self.beam_level, sample.abs(), timing.position);
        follow(
            &mut self.departure_level,
            self.held_peak - self.beam_level,
            timing.weight,
        );

        self.since_crossing += timing.crossing;
        self.longest = self.longest.max(self.since_crossing);
        // Exact zeros lengthen the current half-cycle and never flip polarity.
        if (self.positive && sample < 0.) || (!self.positive && sample > 0.) {
            self.positive = !self.positive;
            self.held_zero = self.since_crossing;
            self.since_crossing = 0.0;
        }
        follow(&mut self.beam_zero, self.held_zero, timing.position);
        follow(
            &mut self.departure_zero,
            (self.beam_zero - self.held_zero).abs(),
            timing.weight,
        );
    }

    fn finish(&mut self) -> Reading {
        let result = Reading {
            peak: self.peak.sqrt() as f32,
            slew: self.slew as f32,
            zero: self.longest as f32,
            beam_slew: self.beam_slew as f32,
            beam_level: self.beam_level as f32,
            beam_zero: self.beam_zero as f32,
            departure_slew: self.departure_slew as f32,
            departure_level: self.departure_level as f32,
            departure_zero: self.departure_zero as f32,
        };
        self.held_peak = self.peak * f64::from(0.382_f32);
        self.peak = 0.;
        self.slew = 0.;
        self.since_crossing = 0.;
        self.longest = 0.;
        result
    }
}

/// Stateful, allocation-free stereo analysis independent of block boundaries.
#[derive(Clone, Debug)]
pub struct Analyzer {
    timing: Timing,
    channels: [Channel; 2],
    count: u32,
}

impl Analyzer {
    /// Configure the window duration and the rate-dependent beam coefficients.
    ///
    /// # Errors
    /// Returns [`InvalidRate`] for non-finite or out-of-range rates.
    pub fn new(rate: f64, precision: Precision) -> Result<Self, InvalidRate> {
        if !crate::SAMPLE_RATES.contains(&rate) {
            return Err(InvalidRate);
        }
        Ok(Self {
            timing: Timing::new(rate, precision),
            channels: Default::default(),
            count: 0,
        })
    }

    /// Number of stereo pairs per displayed column.
    pub fn window_samples(&self) -> u32 {
        self.timing.samples
    }

    pub(crate) fn set_precision(&mut self, precision: Precision) {
        if self.timing.precision != precision {
            self.timing = Timing::new(self.timing.rate, precision);
        }
    }

    /// Discard a partial window and all filter memory.
    pub fn reset(&mut self) {
        self.channels = Default::default();
        self.count = 0;
    }

    /// Observe a stereo sample, emitting all 18 readings together at a window boundary.
    // Keep the sample loop in its caller. An out-of-line push has to return an
    // Option<Frame> for every pair, even between completed windows.
    #[inline(always)]
    pub fn push(&mut self, samples: [f64; 2]) -> Option<Frame> {
        for (channel, input) in self.channels.iter_mut().zip(samples) {
            channel.observe(input, self.timing);
        }
        self.count += 1;
        if self.count == self.timing.samples {
            self.count = 0;
            Some(self.channels.each_mut().map(Channel::finish))
        } else {
            None
        }
    }
}
