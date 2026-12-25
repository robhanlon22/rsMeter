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
    /// Small enough to use as a score-only display.
    pub const MIN: Self = Self {
        width: 160,
        height: 80,
    };
    /// Bound GPU texture and layout sizes even when loading corrupt presets.
    pub const MAX: Self = Self {
        width: 5150,
        height: 2880,
    };

    /// Apply the same limits for host negotiation, user resizing, and state restore.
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

/// One meter's editor state, retained when a host destroys and reopens the view.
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
                size: AtomicU64::new(EditorSize::default().packed()),
                accent: AtomicU32::new(0),
            }),
        }
    }

    /// Last requested dimensions, initially 1280 × 720.
    pub fn size(&self) -> EditorSize {
        let bits = self.preferences.size.load(Relaxed);
        EditorSize {
            width: (bits >> 32) as u32,
            height: bits as u32,
        }
    }

    /// Remember a size accepted by the host.
    pub fn set_size(&self, size: EditorSize) {
        self.preferences
            .size
            .store(size.constrained().packed(), Relaxed);
    }

    /// Set an optional host track color in 24-bit RGB.
    pub fn set_accent(&self, color: Option<u32>) {
        self.preferences
            .accent
            .store(color.map_or(0, |v| 0x1000000 | (v & 0xffffff)), Relaxed);
    }

    pub(crate) fn accent(&self) -> Option<u32> {
        let v = self.preferences.accent.load(Relaxed);
        (v != 0).then_some(v & 0xffffff)
    }

    /// Serialize only persistent settings. Audio history stays transient.
    pub fn state(&self) -> [u8; STATE_SIZE] {
        let mut bytes = [0; STATE_SIZE];
        bytes[..4].copy_from_slice(b"RSM1");
        bytes[4..].copy_from_slice(&self.size().packed().to_le_bytes());
        bytes
    }

    /// Validate the entire state before applying it. Invalid state has no effect.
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
        session.set_size(EditorSize::MIN);
        for bytes in [&saved[1..], &saved[..11], b"RSM1\0\0\0\0\0\0\0\0"] {
            assert_eq!(session.restore(bytes), None);
            assert_eq!(session.size(), EditorSize::MIN);
        }
        assert_eq!(session.restore(&saved), Some(EditorSize::default()));
        assert_eq!(session.size(), EditorSize::default());
    }
}
