//! GPUI view and native window for the desktop meter.
//!
//! Create a [`Session`] for each processor and share it across editor
//! lifetimes. A host embeds an [`Editor`] in a native parent window. The
//! standalone app embeds [`MeterView`] directly and supplies its own timer.
//! Both replay the same [measurement history](rs_meter::Monitor).
#![forbid(unsafe_code)]
mod plot;
mod session;
mod view;
mod window;

pub use session::{EditorSize, STATE_SIZE, Session};
pub use view::MeterView;
pub use window::Editor;
