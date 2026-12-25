//! Run a minimal native host, optionally saving only the test window to the given directory.
#[cfg(target_os = "macos")]
#[path = "../../validation/stimulus.rs"]
mod stimulus;

#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "Lend a native AppKit window to the editor under test"
)]
fn main() -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSWindow,
        NSWindowStyleMask,
    };
    use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};
    use raw_window_handle::{AppKitWindowHandle, WindowHandle};
    use rs_meter::{Meter, Precision, Transport};
    use rs_meter_editor::{Editor, EditorSize, Session};
    use std::{path::PathBuf, process::Command, ptr::NonNull};

    let folder = std::env::args_os().nth(1).map(PathBuf::from);
    let mtm = MainThreadMarker::new().context("expected AppKit main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    app.finishLaunching();
    let mut meter = Meter::default();
    // Exercise the double-precision path with the f64 reference stimulus.
    // At window 813 the score is visible in both full and compact views.
    meter.set_precision(Precision::Double);
    let session = Session::new(meter.monitor());
    let size = session.size();
    let rect = NSRect::new(
        NSPoint::ZERO,
        NSSize::new(size.width.into(), size.height.into()),
    );
    // SAFETY: This is the main thread. The window is retained until after the editor closes.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    };
    let parent = window.contentView().context("missing host view")?;
    let raw = AppKitWindowHandle::new(NonNull::from(&*parent).cast());
    // SAFETY: parent stays alive until all editors have detached.
    let handle = unsafe { WindowHandle::borrow_raw(raw.into()) };
    let run = |seconds| {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
    };
    let capture = |name| -> anyhow::Result<()> {
        app.updateWindows();
        window.displayIfNeeded();
        run(0.35);
        let child = parent.subviews().firstObject().context("editor detached")?;
        ensure!(child.frame() == parent.bounds());
        ensure!(child.layer().context("missing layer")?.frame() == child.bounds());
        ensure!(!child.isHidden());
        if let Some(dir) = &folder {
            let status = Command::new("/usr/sbin/screencapture")
                .args(["-x", "-o", "-l", &window.windowNumber().to_string()])
                .arg(dir.join(format!("{name}.png")))
                .status()?;
            ensure!(status.success(), "could not capture test window");
        }
        Ok(())
    };

    let click = |x, y| -> anyhow::Result<()> {
        let view = parent.subviews().firstObject().context("no editor")?;
        let mouse = |kind| {
            NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, NSPoint::new(x, parent.bounds().size.height - y), NSEventModifierFlags::empty(),
            0., window.windowNumber(), None, 0, 1, 0.,
        ).context("could not create test event")
        };
        view.mouseMoved(&*mouse(NSEventType::MouseMoved)?);
        run(0.06);
        view.mouseDown(&*mouse(NSEventType::LeftMouseDown)?);
        view.mouseUp(&*mouse(NSEventType::LeftMouseUp)?);
        run(0.08);
        Ok(())
    };

    window.center();
    window.orderFrontRegardless();
    let editor = Editor::attach(&session, handle)?;
    ensure!(editor.show());
    run(0.2);
    let mut seed = 12345_u32;
    meter.process(
        Transport::Free,
        (0..1882 * 813).map(|n| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            stimulus::samples(seed, n, n / 1882, n % 1882)
        }),
    );
    capture("host")?;
    click(500., 225.)?;
    ensure!(meter.monitor().paused(), "click on plot did not hold");
    click(1174., 24.)?;
    ensure!(!meter.monitor().paused(), "click on Resume did not release");
    ensure!(editor.hide());
    ensure!(
        parent
            .subviews()
            .firstObject()
            .context("missing editor")?
            .isHidden()
    );
    run(0.08);
    ensure!(editor.show());
    let small = EditorSize {
        width: 640,
        height: 360,
    };
    ensure!(editor.resize(small));
    window.setContentSize(NSSize::new(640., 360.));
    capture("small")?;
    ensure!(session.size() == small);
    drop(editor);
    run(0.1);
    ensure!(parent.subviews().is_empty());
    let reopened = Editor::attach(&session, handle)?;
    ensure!(reopened.show());
    ensure!(reopened.resize(EditorSize::MIN));
    window.setContentSize(NSSize::new(160., 80.));
    capture("compact")?;
    click(55., 45.)?;
    click(55., 45.)?;
    ensure!(!meter.monitor().paused(), "double-click did not resume");
    meter
        .monitor()
        .reader()
        .drain(|frame| assert!(frame.is_none(), "double-click did not reset"));
    drop(reopened);
    run(0.1);
    window.close();
    println!("Host view opened, updated, resized and reopened.");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("This AppKit test host requires macOS.");
}
