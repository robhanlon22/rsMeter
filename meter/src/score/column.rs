//! Convert one pair of readings into the original 600-unit plot coordinates.
use crate::{Frame, Reading};

/// Trend line in the original 600-unit vertical coordinate system.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beam {
    /// Position measured down from the top for zero crossings and up
    /// from the lane bottom for level and slew.
    pub position: f32,
    /// Short-term deviation, also used for the moving bar's half-width.
    pub width: f32,
}

/// Color and geometry for one channel. Each lane is 200 plot units high.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dots {
    /// Height of the peak in the center lane.
    pub peak: f32,
    /// Weight of the peak marker.
    pub peak_size: f32,
    /// Height of the slew in the lower lane.
    pub slew: f32,
    /// Weight of the slew marker.
    pub slew_size: f32,
    /// Zero-crossing position, measured downward from the top.
    pub bass: f32,
    /// Weight of the zero-crossing marker.
    pub bass_size: f32,
    /// Shared RGB intensity of the markers before display clipping.
    pub color: [f32; 3],
    /// Height of the clipping streak for this channel.
    pub clip: f32,
}

impl Dots {
    fn new(input: Reading) -> Self {
        let peak = input.peak * 200.0;
        let slew = input.slew.sqrt() * 300.0;
        let zero = (input.zero.sqrt() * 6.0 - 6.0).clamp(0., 192.);
        let bass = (zero.sqrt() * 16.18034 - 20.0).min(199.);
        let difference = peak * 0.94543344 - slew;
        let peak_size = (input.peak * 64.0) / (difference.abs() + 6.18034);
        // Silence or an underflowed dot must not pass an infinite phase to sin.
        let (peak_size, slew_size) = if peak_size > 0.1618 / f32::MAX {
            (
                peak_size,
                (0.1618 / peak_size).sin() * 6.18 + slew.sqrt() * 0.1618,
            )
        } else {
            (0., 0.)
        };
        let bass_size = (zero * 0.1 * input.peak).sqrt();
        let color = if peak_size > 1.0 {
            [
                (-difference).max(0.) * 0.029,
                difference.max(0.) * 0.012,
                1.,
            ]
        } else if slew > peak {
            [((64. + slew) / 128.).min(1.), 0., 0.]
        } else {
            [0., ((160. - peak) / 160.).max(0.), 0.]
        };
        Self {
            peak,
            peak_size,
            slew,
            slew_size,
            bass,
            bass_size,
            color,
            clip: 0.,
        }
    }
}

/// One column of display geometry produced by [`crate::Scorer::advance`].
///
/// A column retains the colors and marker sizes that went with its
/// measurements. Reflow it without recomputing the score.
#[derive(Clone, Copy, Debug, Default)]
pub struct Column {
    /// Left and right signal markers.
    pub dots: [Dots; 2],
    /// Zero-crossing reference.
    pub zero: Beam,
    /// Rectified level reference.
    pub level: Beam,
    /// Rate of change reference.
    pub slew: Beam,
    /// Slowly changing balance color, before RGB clipping.
    pub tone: [f32; 3],
    /// Vertical position of the dark dot in the color strip.
    pub mark: f32,
    /// Weight of the ribbon dot. It also controls the height and offset
    /// of the mark. Clamp it to the display range when drawing opacity.
    pub opacity: f32,
}

impl Column {
    pub(super) fn new(frame: Frame) -> Self {
        let [l, r] = frame;
        let dots = frame.map(Dots::new);
        let crossing = ((l.beam_zero.max(r.beam_zero) * 0.5).sqrt() * 6. - 6.).max(0.);
        let zero = (crossing.sqrt() * 20.3 - 20.).max(0.618034);
        let level = l.beam_level.max(r.beam_level);
        let slew = l.departure_slew.max(r.departure_slew);
        let peak = l.peak.max(r.peak);
        Self {
            dots,
            zero: Beam {
                position: zero,
                width: (l.departure_zero.max(r.departure_zero) * (1.618 / zero.sqrt()))
                    .min(dots[0].peak.max(dots[1].peak) * 0.05),
            },
            level: Beam {
                position: level.sqrt() * 205.,
                width: (l.departure_level.max(r.departure_level) * 16.18034)
                    .abs()
                    .sqrt()
                    / (level.abs() + 0.075),
            },
            slew: Beam {
                position: l.beam_slew.max(r.beam_slew).sqrt() * 825.,
                width: (0.001 / (slew * slew).max(0.0001)) * (peak * peak * 4.).min(1.),
            },
            ..Self::default()
        }
    }
}
