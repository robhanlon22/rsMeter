//! A CLAP host owns the parent. The GPUI editor exists between set_parent and destroy.
use super::Main;
use airwindows_clap_core::{preferred_api, supports};
use clack_extensions::{
    gui::{AspectRatioStrategy, GuiConfiguration, GuiResizeHints, GuiSize, PluginGuiImpl, Window},
    track_info::PluginTrackInfoImpl,
};
use clack_plugin::prelude::PluginError;
use rs_meter_editor::{Editor, EditorSize};
use std::rc::Rc;

const INVALID: PluginError = PluginError::Message("invalid CLAP editor request");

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
        supports(configuration)
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        preferred_api()
    }

    fn create(&self, configuration: GuiConfiguration<'_>) -> Result<(), PluginError> {
        if !supports(configuration) {
            return Err(INVALID);
        }
        self.gui.create(|| {
            self.changed();
            Ok(())
        })
    }

    fn destroy(&self) {
        self.gui.destroy();
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        // Baseview follows the native device scale when a window moves between screens.
        (scale.is_finite() && scale > 0.)
            .then_some(())
            .ok_or(INVALID)
    }

    fn get_size(&self) -> Option<GuiSize> {
        self.gui.is_created().then(|| clap(self.session.size()))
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
        if size != size.constrained() {
            return Err(INVALID);
        }
        // The child checks when resizing is allowed. Session owns the size
        // across state loads, resizes and editor reopenings.
        self.gui.set_size(())?;
        if let Ok(editor) = self.gui.view() {
            editor.resize(size).then_some(()).ok_or(INVALID)
        } else {
            self.session.set_size(size);
            Ok(())
        }
    }

    fn set_parent(&self, parent: Window<'_, '_>) -> Result<(), PluginError> {
        self.gui.attach(parent, |handle, ()| {
            Editor::attach(&self.session, handle)
                .map(Rc::new)
                .map_err(|_| PluginError::Message("failed to create the GPUI editor"))
        })
    }

    fn set_transient(&self, _: Window<'_, '_>) -> Result<(), PluginError> {
        Err(INVALID)
    }

    fn show(&self) -> Result<(), PluginError> {
        self.gui.view()?.show().then_some(()).ok_or(INVALID)
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.gui.view()?.hide().then_some(()).ok_or(INVALID)
    }
}
