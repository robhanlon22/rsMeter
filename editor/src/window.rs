//! Connect each host's native parent and size negotiation to the same GPUI view.
use crate::{EditorSize, MeterView, Session};
use airwindows_gpui::{
    baseview::{WindowSettings, dpi::NativeSize},
    raw_window_handle::WindowHandle,
};
use std::time::Duration;

/// Native editor. Create, resize and drop on the host GUI thread before the parent is released.
#[derive(Debug)]
pub struct Editor {
    window: airwindows_gpui::Editor,
    session: Session,
}

impl EditorSize {
    fn native(self) -> NativeSize<u32> {
        NativeSize::new(self.width, self.height)
    }
}

impl Editor {
    /// Create a hidden editor inside a native DAW parent.
    ///
    /// # Errors
    /// Returns an error if the native child view or GPU renderer cannot be created.
    pub fn attach(session: &Session, parent: WindowHandle<'_>) -> anyhow::Result<Self> {
        let settings = WindowSettings::new()
            .with_title(rs_meter::NAME)
            .with_size(session.size().native())
            .with_min_size(EditorSize::MIN.native())
            .with_max_size(EditorSize::MAX.native());
        let model = session.clone();
        let sizes = session.clone();
        let window = airwindows_gpui::Editor::attach(
            parent,
            settings,
            Duration::from_millis(33),
            move |_| MeterView::new(model),
            MeterView::tick,
            move |size| {
                sizes.set_size(EditorSize {
                    width: size.width,
                    height: size.height,
                })
            },
        )?;
        Ok(Self {
            window,
            session: session.clone(),
        })
    }

    /// Make the child visible.
    pub fn show(&self) -> bool {
        self.window.show()
    }

    /// Temporarily hide the child without losing its history.
    pub fn hide(&self) -> bool {
        self.window.hide()
    }

    /// Apply a negotiated size and remember it for the next open.
    pub fn resize(&self, size: EditorSize) -> bool {
        if size != size.constrained() || !self.window.resize(size.native()) {
            return false;
        }
        // The host can request state immediately, before the native resize event arrives.
        self.session.set_size(size);
        true
    }
}
