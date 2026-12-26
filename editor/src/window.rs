//! Connect each host's native parent and size negotiation to the same GPUI view.
use crate::{EditorSize, MeterView, Session};
use airwindows_gpui::{
    baseview::{WindowSettings, dpi::NativeSize},
    raw_window_handle::WindowHandle,
};
use std::time::Duration;

/// Native child window owned by a plug-in instance.
///
/// Create, show, resize, hide, and drop the editor on the host GUI thread.
/// Keep the parent alive until the editor has been dropped. Reuse the same
/// [`Session`] when opening a replacement window.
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
    /// Attach a hidden child at [`Session::size`]. Call [`Self::show`] when
    /// the host is ready to display it.
    ///
    /// # Errors
    /// Returns an error if child creation, the refresh timer, or renderer
    /// setup fails. On macOS this also fails outside the AppKit main thread.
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

    /// Request visibility and a refresh. Return `false` if either request fails.
    pub fn show(&self) -> bool {
        self.window.show()
    }

    /// Hide the child and suspend refreshes. Measurement can continue.
    /// Return `false` if the native hide or event poll request fails.
    pub fn hide(&self) -> bool {
        self.window.hide()
    }

    /// Request a negotiated size and record it immediately on success.
    /// Return `false` if the size is outside the limits of [`EditorSize`]
    /// or the native window rejects it.
    pub fn resize(&self, size: EditorSize) -> bool {
        if size != size.constrained() || !self.window.resize(size.native()) {
            return false;
        }
        // The host can request state immediately, before the native resize event arrives.
        self.session.set_size(size);
        true
    }
}
