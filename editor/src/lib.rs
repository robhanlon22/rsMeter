//! GPUI meter shared by the standalone app and native plug-in editors.
#![forbid(unsafe_code)]
mod plot;
mod session;
mod sweep;
mod view;
mod window;

pub use session::{EditorSize, STATE_SIZE, Session};
pub use view::MeterView;
pub use window::Editor;
