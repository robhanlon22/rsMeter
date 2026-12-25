//! Minimal parent for native editor attachment. All AppKit calls run on the main thread.
use anyhow::{Context, Result, ensure};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSApplication, NSBackingStoreType, NSView, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};
use objc2_quartz_core::CALayer;
use std::{ffi::c_void, ptr::NonNull};

pub(super) struct Window {
    pub(super) parent: Retained<NSView>,
    window: Retained<NSWindow>,
}

impl Window {
    pub(super) fn new() -> Result<Self> {
        let main = MainThreadMarker::new().context("AppKit main thread")?;
        let app = NSApplication::sharedApplication(main);
        if !app.isRunning() {
            app.finishLaunching();
        }
        // SAFETY: Initialize the window on the main thread and keep ownership through close.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(main),
                NSRect::new(NSPoint::ZERO, NSSize::new(640., 360.)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.center();
        window.orderFrontRegardless();
        let parent = window.contentView().context("no content view")?;
        Ok(Self { window, parent })
    }

    pub(super) const PLATFORM: vst3::Steinberg::FIDString = vst3::Steinberg::kPlatformTypeNSView;

    pub(super) fn clap(&self) -> clack_extensions::gui::Window<'static, '_> {
        // SAFETY: The NSView remains owned by this host for the borrowed lifetime.
        unsafe { clack_extensions::gui::Window::from_cocoa_nsview(self.ptr()) }
    }

    pub(super) fn verify_child(&self) -> Result<()> {
        self.verify(&self.parent)
    }

    pub(super) fn ptr(&self) -> *mut c_void {
        NonNull::from(&*self.parent).cast().as_ptr()
    }

    pub(super) fn resize(&self, w: f64, h: f64) {
        self.window.setContentSize(NSSize::new(w, h));
    }

    pub(super) fn verify(&self, view: &NSView) -> Result<()> {
        self.window.displayIfNeeded();
        run_loop();
        let children = view.subviews();
        ensure!(children.len() == 1, "expected one rendering surface");
        let child = children.firstObject().context("missing GPUI surface")?;
        ensure!(
            !child.isHidden() && child.window().is_some(),
            "editor hidden or detached"
        );
        ensure!(
            child.frame() == view.bounds(),
            "child {:?} does not fill parent {:?}",
            child.frame(),
            view.bounds()
        );
        let layer = child.layer().context("missing Metal layer")?;
        ensure!(
            CALayer::frame(&layer) == child.bounds(),
            "incorrect layer bounds"
        );
        Ok(())
    }

    pub(super) fn detached(&self) -> Result<()> {
        run_loop();
        ensure!(self.parent.subviews().is_empty(), "orphaned editor");
        Ok(())
    }
}

fn run_loop() {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.12));
}

impl Drop for Window {
    fn drop(&mut self) {
        self.window.close();
    }
}
