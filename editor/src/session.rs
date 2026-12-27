//! Per-instance preferences shared by the host and views. No audio-thread access.
use rs_meter::Monitor;
use std::sync::{
    Arc,
    atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
};

/// Dimensions in the host's coordinate system (points on macOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorSize {
    /// Width in host units.
    pub width: u32,
    /// Height in host units.
    pub height: u32,
}

impl EditorSize {
    /// Smallest accepted size, 160 × 80 host units.
    pub const MIN: Self = Self {
        width: 160,
        height: 80,
    };
    /// Largest accepted size, 5,150 × 2,880 host units.
    pub const MAX: Self = Self {
        width: 5150,
        height: 2880,
    };

    /// Clamp each dimension independently to [`Self::MIN`] and [`Self::MAX`].
    /// [`Session::restore`] rejects out-of-range records instead of clamping them.
    pub fn constrained(self) -> Self {
        Self {
            width: self.width.clamp(Self::MIN.width, Self::MAX.width),
            height: self.height.clamp(Self::MIN.height, Self::MAX.height),
        }
    }

    fn packed(self) -> u64 {
        (u64::from(self.width) << 32) | u64::from(self.height)
    }
}

impl Default for EditorSize {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
        }
    }
}

#[derive(Debug)]
struct Preferences {
    size: AtomicU64,
    accent: AtomicU32,
}

/// Preferences and monitor shared by the views of one meter.
///
/// Clones share changes immediately. Hosts can save the size separately
/// from the transient track color, hold state, and measurements.
///
/// ```
/// use rs_meter::Meter;
/// use rs_meter_editor::{EditorSize, Session};
///
/// let meter = Meter::default();
/// let session = Session::new(meter.monitor());
/// let small = EditorSize { width: 640, height: 360 };
/// session.set_size(small);
/// let saved = session.state();
/// let restored = Session::new(meter.monitor());
/// assert_eq!(restored.restore(&saved), Some(small));
/// assert_eq!(restored.restore(&saved[..8]), None);
/// assert_eq!(restored.size(), small);
/// ```
#[derive(Clone, Debug)]
pub struct Session {
    pub(crate) monitor: Monitor,
    preferences: Arc<Preferences>,
}

/// Bytes required for a versioned editor size.
pub const STATE_SIZE: usize = 12;

impl Session {
    /// Connect a view to one audio processor.
    pub fn new(monitor: Monitor) -> Self {
        Self {
            monitor,
            preferences: Arc::new(Preferences {
                // Zero cannot represent a valid editor size.
                size: AtomicU64::new(0),
                accent: AtomicU32::new(0),
            }),
        }
    }

    /// Last accepted or restored size, including an explicit default size.
    /// A new session has no preference until the host sets or restores one.
    pub fn saved_size(&self) -> Option<EditorSize> {
        let bits = self.preferences.size.load(Relaxed);
        (bits != 0).then_some(EditorSize {
            width: (bits >> 32) as u32,
            height: bits as u32,
        })
    }

    /// Last requested dimensions, initially 1280 × 720.
    pub fn size(&self) -> EditorSize {
        self.saved_size().unwrap_or_default()
    }

    /// Remember the size after [clamping both dimensions](EditorSize::constrained).
    pub fn set_size(&self, size: EditorSize) {
        self.preferences
            .size
            .store(size.constrained().packed(), Relaxed);
    }

    /// Use the low 24 bits as a track color in `0xRRGGBB` order.
    /// Pass `None` to restore the default accent.
    pub fn set_accent(&self, color: Option<u32>) {
        self.preferences
            .accent
            .store(color.map_or(0, |v| 0x1000000 | (v & 0xffffff)), Relaxed);
    }

    pub(crate) fn accent(&self) -> Option<u32> {
        let v = self.preferences.accent.load(Relaxed);
        (v != 0).then_some(v & 0xffffff)
    }

    /// Encode the size as `RSM1` followed by a little-endian 64-bit word.
    /// Width occupies the upper 32 bits and height occupies the lower 32.
    pub fn state(&self) -> [u8; STATE_SIZE] {
        let mut bytes = [0; STATE_SIZE];
        bytes[..4].copy_from_slice(b"RSM1");
        bytes[4..].copy_from_slice(&self.size().packed().to_le_bytes());
        bytes
    }

    /// Apply a record produced by [`Self::state`] and return the restored size.
    /// A wrong length, header, or out-of-range size returns `None` without
    /// changing the session.
    pub fn restore(&self, bytes: &[u8]) -> Option<EditorSize> {
        let bits = u64::from_le_bytes(bytes.strip_prefix(b"RSM1")?.try_into().ok()?);
        let size = EditorSize {
            width: (bits >> 32) as u32,
            height: bits as u32,
        };
        if size != size.constrained() {
            return None;
        }
        self.set_size(size);
        Some(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rs_meter::Meter;

    #[test]
    fn state_round_trips_atomically_and_rejects_invalid_sizes() {
        let session = Session::new(Meter::default().monitor());
        let saved = session.state();
        assert_eq!(session.saved_size(), None);
        session.set_size(EditorSize::default());
        assert_eq!(session.saved_size(), Some(EditorSize::default()));
        assert_eq!(session.state(), saved);
        session.set_size(EditorSize::MIN);
        for bytes in [&saved[1..], &saved[..11], b"RSM1\0\0\0\0\0\0\0\0"] {
            assert_eq!(session.restore(bytes), None);
            assert_eq!(session.size(), EditorSize::MIN);
        }
        assert_eq!(session.restore(&saved), Some(EditorSize::default()));
        assert_eq!(session.size(), EditorSize::default());
        assert_eq!(session.saved_size(), Some(EditorSize::default()));
    }
}
