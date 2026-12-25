//! A plain X11 parent. This also runs under Xvfb with a software Vulkan device.
use anyhow::{Result, ensure};
use std::{
    ffi::c_void,
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    COPY_DEPTH_FROM_PARENT,
    connection::Connection,
    protocol::xproto::{ConnectionExt, CreateWindowAux, ImageFormat, MapState, WindowClass},
    rust_connection::RustConnection,
};

pub(super) struct Window {
    connection: RustConnection,
    id: u32,
}

impl Window {
    pub(super) const PLATFORM: vst3::Steinberg::FIDString =
        vst3::Steinberg::kPlatformTypeX11EmbedWindowID;

    pub(super) fn new() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let screen = &connection.setup().roots[screen];
        let id = connection.generate_id()?;
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                id,
                screen.root,
                0,
                0,
                640,
                360,
                0,
                WindowClass::INPUT_OUTPUT,
                screen.root_visual,
                &CreateWindowAux::new(),
            )?
            .check()?;
        connection.map_window(id)?.check()?;
        Ok(Self { connection, id })
    }

    pub(super) fn ptr(&self) -> *mut c_void {
        self.id as usize as *mut c_void
    }

    pub(super) fn clap(&self) -> clack_extensions::gui::Window<'static, '_> {
        clack_extensions::gui::Window::from_x11_handle(self.id.into())
    }

    pub(super) fn verify_child(&self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let c = &self.connection;
        let mut brightest = None;
        loop {
            let children = c.query_tree(self.id)?.reply()?.children;
            if let [child] = children[..]
                && c.get_window_attributes(child)?.reply()?.map_state == MapState::VIEWABLE
            {
                let geo = c.get_geometry(child)?.reply()?;
                ensure!(
                    (geo.width, geo.height) == (640, 360),
                    "unexpected child geometry {geo:?}"
                );
                // Wait for actual GPUI painting on the X11 event thread. A mapped
                // window with no scan lines or header text is not sufficient.
                let image = c
                    .get_image(ImageFormat::Z_PIXMAP, child, 0, 0, 640, 100, u32::MAX)?
                    .reply()?;
                brightest = image
                    .data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter_map(|p| p[..3].iter().min().copied())
                    .max();
                if brightest.is_some_and(|v| v > 190) {
                    return Ok(());
                }
            }
            ensure!(
                Instant::now() < deadline,
                "X11 meter did not paint, children {children:?}, brightest gray {brightest:?}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    // Exclude the header, which also changes with the host sample rate. At
    // 44.1 kHz this block publishes a reading. At 192 kHz it clears the plot
    // without completing a new window. Either change must reach the renderer.
    pub(super) fn plot(&self) -> Result<Vec<u8>> {
        let children = self.connection.query_tree(self.id)?.reply()?.children;
        ensure!(children.len() == 1, "expected one X11 editor");
        let image = self
            .connection
            .get_image(
                ImageFormat::Z_PIXMAP,
                children[0],
                98,
                40,
                542,
                320,
                u32::MAX,
            )?
            .reply()?;
        Ok(image.data)
    }

    pub(super) fn verify_update(&self, before: &[u8]) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.plot()? == before {
            ensure!(
                Instant::now() < deadline,
                "X11 meter did not update after processing"
            );
            thread::sleep(Duration::from_millis(33));
        }
        Ok(())
    }

    pub(super) fn detached(&self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self
            .connection
            .query_tree(self.id)?
            .reply()?
            .children
            .is_empty()
        {
            ensure!(Instant::now() < deadline, "orphaned X11 meter");
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}
