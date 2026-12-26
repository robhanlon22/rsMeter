//! Sparse LV2 time:Position updates. Event offsets are relative to a run,
//! while time:frame is an absolute position in the host project.
use rs_meter::Transport;
use std::{ffi::c_void, mem::MaybeUninit, ops::Range, slice};

#[derive(Clone, Copy)]
pub(super) struct Ids {
    pub(super) sequence: u32,
    pub(super) object: u32,
    pub(super) position: u32,
    pub(super) speed: u32,
    pub(super) frame: u32,
    pub(super) float: u32,
    pub(super) long: u32,
    pub(super) frame_time: u32,
}

#[derive(Default, Clone, Copy, Debug)]
pub(super) struct Clock {
    speed: Option<f32>,
    frame: f64,
}

impl Clock {
    fn state(self) -> Transport {
        match self.speed {
            Some(speed) if speed != 0. => Transport::Playing,
            Some(_) if self.frame > 0. => Transport::Stopped,
            _ => Transport::Free,
        }
    }

    /// Render every frame exactly once. A disconnected port has no clock.
    /// An empty but connected sequence keeps the previous transport state.
    pub(super) fn segments(
        &mut self,
        sequence: Option<(Ids, Atoms<'_>)>,
        frames: usize,
        mut render: impl FnMut(Range<usize>, Transport),
    ) {
        if sequence.is_none() {
            *self = Self::default();
        }
        let mut start = 0;
        if let Some((ids, mut events)) = sequence
            && let Some(unit) = events.header(0)
            && (unit == 0 || unit == ids.frame_time)
        {
            while let Some((time, kind, body)) = events.entry() {
                let Ok(offset) = usize::try_from(i64::from_ne_bytes(time)) else {
                    continue;
                };
                if kind != ids.object || offset < start || offset > frames {
                    continue;
                }
                let Some(update) = position(ids, body) else {
                    continue;
                };
                if start < offset {
                    render(start..offset, self.state());
                    self.advance(offset - start);
                    start = offset;
                }
                if let Some(speed) = update.speed {
                    self.speed = Some(speed);
                }
                if let Some(frame) = update.frame {
                    self.frame = frame as f64;
                }
            }
        }
        // Even zero frames or an event at the end can change the displayed hold.
        render(start..frames, self.state());
        self.advance(frames - start);
    }

    fn advance(&mut self, count: usize) {
        self.frame += f64::from(self.speed.unwrap_or(0.)) * count as f64;
    }
}

#[derive(Default)]
struct Position {
    speed: Option<f32>,
    frame: Option<i64>,
}

fn position(ids: Ids, mut body: Atoms<'_>) -> Option<Position> {
    if body.header(4)? != ids.position {
        return None;
    }
    let mut update = Position::default();
    while !body.0.is_empty() {
        let (key, kind, value) = body.entry()?;
        let key = u32::from_ne_bytes(key);
        if key == ids.speed {
            if kind != ids.float || value.0.len() != 4 {
                return None;
            }
            let speed = f32::from_ne_bytes(value.field(0)?);
            if !speed.is_finite() {
                return None;
            }
            update.speed = Some(speed);
        } else if key == ids.frame {
            if kind != ids.long || value.0.len() != 8 {
                return None;
            }
            update.frame = Some(i64::from_ne_bytes(value.field(0)?));
        }
    }
    Some(update)
}

// LV2 advances by the padded size but need not initialize the padding.
// Keep it out of every typed read, including the sequence's unused word.
pub(super) struct Atoms<'a>(&'a [MaybeUninit<u8>]);

#[expect(
    unsafe_code,
    reason = "Borrow only initialized fields of padded LV2 atoms"
)]
impl<'a> Atoms<'a> {
    /// The host lends the declared extent and initializes all typed fields
    /// of its sequence, events and properties for the duration of this run.
    pub(super) unsafe fn sequence(port: *mut c_void, expected: u32) -> Option<Self> {
        if port.is_null() {
            return None;
        }
        let word = port.cast::<u32>();
        // SAFETY: A connected Atom port contains the size/type header.
        let (len, kind) = unsafe { (word.read_unaligned() as usize, word.add(1).read_unaligned()) };
        if kind != expected || len < 8 || len > isize::MAX as usize - 8 {
            return None;
        }
        // SAFETY: The host supplies this extent, including any alignment gaps.
        Some(Self(unsafe {
            slice::from_raw_parts(word.add(2).cast(), len)
        }))
    }

    fn field<const N: usize>(&self, offset: usize) -> Option<[u8; N]> {
        let field = self.0.get(offset..)?.first_chunk::<N>()?;
        // SAFETY: Only the required unit, time, type, key, length and typed
        // values are read. The bounds check covers all N bytes of this field.
        Some(unsafe { field.as_ptr().cast::<[u8; N]>().read() })
    }

    fn header(&mut self, offset: usize) -> Option<u32> {
        let word = u32::from_ne_bytes(self.field(offset)?);
        self.0 = self.0.get(8..)?;
        Some(word)
    }

    // An event starts with an i64 time, a property with a u32 key and context.
    // Both have a size/type pair and an eight-byte-padded body after that.
    fn entry<const N: usize>(&mut self) -> Option<([u8; N], u32, Self)> {
        let prefix = self.field(0)?;
        let size = u32::from_ne_bytes(self.field(8)?) as usize;
        let kind = u32::from_ne_bytes(self.field(12)?);
        let (body, next) = self
            .0
            .get(16..)?
            .split_at_checked(size.checked_next_multiple_of(8)?)?;
        self.0 = next;
        Some((prefix, kind, Self(&body[..size])))
    }
}

#[cfg(test)]
mod tests;
