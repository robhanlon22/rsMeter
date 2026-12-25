//! A CLAP host owns the parent. The GPUI editor exists between set_parent and destroy.
use super::Main;
use clack_extensions::{
    gui::{
        AspectRatioStrategy, GuiApiType, GuiConfiguration, GuiResizeHints, GuiSize, PluginGuiImpl,
        Window,
    },
    track_info::PluginTrackInfoImpl,
};
use clack_plugin::prelude::PluginError;
use raw_window_handle::HasWindowHandle;
use rs_meter_editor::{Editor, EditorSize};
use std::cell::{Cell, RefCell};

const INVALID: PluginError = PluginError::Message("invalid CLAP editor request");

#[derive(Default)]
pub(super) struct Gui {
    created: Cell<bool>,
    editor: RefCell<Option<Editor>>,
}

fn native(size: GuiSize) -> EditorSize {
    EditorSize {
        width: size.width,
        height: size.height,
    }
}

fn clap(size: EditorSize) -> GuiSize {
    GuiSize {
        width: size.width,
        height: size.height,
    }
}

impl PluginGuiImpl for Main<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration<'_>) -> bool {
        !configuration.is_floating
            && Some(configuration.api_type) == GuiApiType::default_for_current_platform()
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration {
            api_type: GuiApiType::default_for_current_platform()?,
            is_floating: false,
        })
    }

    fn create(&self, configuration: GuiConfiguration<'_>) -> Result<(), PluginError> {
        if !self.is_api_supported(configuration) || self.gui.created.replace(true) {
            return Err(INVALID);
        }
        self.changed();
        Ok(())
    }

    fn destroy(&self) {
        self.gui.created.set(false);
        let editor = self.gui.editor.take();
        drop(editor);
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        // Baseview follows the native device scale when a window moves between screens.
        (scale.is_finite() && scale > 0.)
            .then_some(())
            .ok_or(INVALID)
    }

    fn get_size(&self) -> Option<GuiSize> {
        self.gui.created.get().then(|| clap(self.session.size()))
    }

    fn can_resize(&self) -> bool {
        true
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        Some(GuiResizeHints {
            can_resize_horizontally: true,
            can_resize_vertically: true,
            strategy: AspectRatioStrategy::Disregard,
        })
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        let bounded = native(size).constrained();
        (bounded.width <= size.width && bounded.height <= size.height).then(|| clap(bounded))
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        let size = native(size);
        if !self.gui.created.get() || size != size.constrained() {
            return Err(INVALID);
        }
        if let Some(editor) = self.gui.editor.try_borrow().map_err(|_| INVALID)?.as_ref() {
            editor.resize(size).then_some(()).ok_or(INVALID)
        } else {
            self.session.set_size(size);
            Ok(())
        }
    }

    fn set_parent(&self, parent: Window<'_, '_>) -> Result<(), PluginError> {
        if !self.gui.created.get()
            || Some(parent.api_type()) != GuiApiType::default_for_current_platform()
            || parent.as_generic_ptr().is_null()
            || self.gui.editor.borrow().is_some()
        {
            return Err(INVALID);
        }
        let handle = parent.window_handle().map_err(|_| INVALID)?;
        let editor = Editor::attach(&self.session, handle)
            .map_err(|_| PluginError::Message("failed to create the GPUI editor"))?;
        self.gui.editor.replace(Some(editor));
        Ok(())
    }

    fn set_transient(&self, _: Window<'_, '_>) -> Result<(), PluginError> {
        Err(INVALID)
    }

    fn show(&self) -> Result<(), PluginError> {
        self.gui
            .editor
            .borrow()
            .as_ref()
            .is_some_and(Editor::show)
            .then_some(())
            .ok_or(INVALID)
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.gui
            .editor
            .borrow()
            .as_ref()
            .is_some_and(Editor::hide)
            .then_some(())
            .ok_or(INVALID)
    }
}
