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
    use airwindows_host_kit::Window;
    use anyhow::{Context, ensure};
    use objc2_app_kit::{
        NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
        NSEvent, NSEventModifierFlags, NSEventType,
    };
    use objc2_foundation::{NSDate, NSPoint, NSRunLoop, NSString};
    use raw_window_handle::{AppKitWindowHandle, WindowHandle};
    use rs_meter::{Meter, Precision, Transport};
    use rs_meter_editor::{Editor, EditorSize, Session};
    use std::{path::PathBuf, process::Command, ptr::NonNull};

    let folder = std::env::args_os().nth(1).map(PathBuf::from);
    if let Some(dir) = &folder {
        ensure!(dir.is_dir(), "expected an existing capture directory");
    }
    let mut meter = Meter::default();
    // At window 813 the score is visible in both full and compact views.
    meter.set_precision(Precision::Double);
    let session = Session::new(meter.monitor());
    let size = session.size();
    let window = Window::new(size.width.try_into()?, size.height.try_into()?)?;
    let parent = window.parent();
    // SAFETY: These immutable appearance names belong to AppKit. Override
    // just this parent, leaving the desktop and other tests untouched.
    let (light, dark) = unsafe {
        (
            NSAppearance::appearanceNamed(NSAppearanceNameAqua).context("no Aqua")?,
            NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).context("no Dark Aqua")?,
        )
    };
    parent.setAppearance(Some(&dark));
    let number = parent
        .window()
        .context("missing host window")?
        .windowNumber();
    let raw = AppKitWindowHandle::new(NonNull::from(parent).cast());
    // SAFETY: parent stays alive until all editors have detached.
    let handle = unsafe { WindowHandle::borrow_raw(raw.into()) };
    let run = |seconds| {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
    };
    let capture = |name| -> anyhow::Result<()> {
        window.verify_child()?;
        if let Some(dir) = &folder {
            // Let AppKit commit the window and present the next Metal frame
            // after a host appearance change, including on a held sweep.
            run(0.60);
            run(0.35);
            let file = dir.join(format!("{name}.png"));
            let status = Command::new("/usr/sbin/screencapture")
                .args(["-x", "-o", "-l", &number.to_string()])
                .arg(&file)
                .status()?;
            // screencapture can report success even if the write failed.
            ensure!(
                status.success() && file.metadata().is_ok_and(|m| m.is_file() && m.len() > 0),
                "could not capture {name}"
            );
        }
        Ok(())
    };

    let click = |x, y| -> anyhow::Result<()> {
        let view = parent.subviews().firstObject().context("no editor")?;
        let mouse = |kind| {
            NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, NSPoint::new(x, parent.bounds().size.height - y), NSEventModifierFlags::empty(),
            0., number, None, 0, 1, 0.,
        ).context("could not create test event")
        };
        view.mouseMoved(&*mouse(NSEventType::MouseMoved)?);
        run(0.06);
        view.mouseDown(&*mouse(NSEventType::LeftMouseDown)?);
        view.mouseUp(&*mouse(NSEventType::LeftMouseUp)?);
        run(0.08);
        Ok(())
    };

    let key = |code, text: &str| -> anyhow::Result<()> {
        let view = parent.subviews().firstObject().context("no editor")?;
        let chars = NSString::from_str(text);
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::ZERO, NSEventModifierFlags::empty(), 0., number, None,
                &chars, &chars, false, code,
            ).context("no key event")?;
            if kind == NSEventType::KeyDown {
                view.keyDown(&event);
            } else {
                view.keyUp(&event);
            }
        }
        run(0.1);
        Ok(())
    };

    let editor = Editor::attach(&session, handle)?;
    ensure!(editor.show());
    run(0.2);
    key(48, "\t")?;
    key(36, "\r")?;
    ensure!(meter.monitor().paused(), "keyboard Hold");
    key(48, "\t")?;
    key(49, " ")?;
    ensure!(!meter.monitor().paused(), "keyboard Reset");
    key(53, "\u{1b}")?;
    let mut seed = 12345_u32;
    // Round the test signal's square edges so the example shows the slew
    // dots inside their lane. The reference comparison uses the raw signal.
    let mut smooth = [0.; 2];
    meter.process(
        Transport::Free,
        (0..1882 * 813).map(|n| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let input = stimulus::samples(seed, n, n / 1882, n % 1882);
            for (y, x) in smooth.iter_mut().zip(input) {
                *y += 0.04 * (x - *y);
            }
            smooth
        }),
    );
    capture("host")?;
    parent.setAppearance(Some(&light));
    capture("light")?;
    click(500., 225.)?;
    ensure!(meter.monitor().paused(), "click on plot did not hold");
    capture("held")?;
    parent.setAppearance(Some(&dark));
    capture("held-dark")?;
    click(35., 706.)?;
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
    window.resize(small.width.into(), small.height.into());
    capture("small")?;
    ensure!(session.size() == small);
    // Short windows move Hold and Resume under the plot.
    click(547., 343.)?;
    ensure!(meter.monitor().paused(), "short view did not hold");
    click(547., 343.)?;
    ensure!(!meter.monitor().paused(), "short view did not resume");
    drop(editor);
    window.detached()?;
    let reopened = Editor::attach(&session, handle)?;
    ensure!(reopened.show());
    ensure!(reopened.resize(EditorSize::MIN));
    window.resize(EditorSize::MIN.width.into(), EditorSize::MIN.height.into());
    capture("compact")?;
    parent.setAppearance(Some(&light));
    capture("compact-light")?;
    key(48, "\t")?;
    key(36, "\r")?;
    ensure!(meter.monitor().paused(), "compact keyboard Hold");
    key(36, "\r")?;
    ensure!(!meter.monitor().paused(), "compact keyboard Resume");
    click(115., 45.)?;
    click(115., 45.)?;
    ensure!(!meter.monitor().paused(), "double-click did not resume");
    meter
        .monitor()
        .reader()
        .drain(|frame| assert!(frame.is_none(), "double-click did not reset"));
    drop(reopened);
    window.detached()?;
    println!("Host view opened, updated, resized and reopened.");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("This AppKit test host requires macOS.");
}
