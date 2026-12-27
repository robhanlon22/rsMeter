//! AUv2 Cocoa view factory. The registry connects the opaque AudioUnit passed
//! by AppKit to a read-only session. It is never used by a render selector.
use crate::{BUSY, Status};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, rc::Retained,
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_audio_toolbox::{AudioUnit, AudioUnitCocoaViewInfo};
use objc2_core_foundation::{CFRetained, CFString, CFURL};
use objc2_foundation::{NSBundle, NSObjectProtocol, NSPoint, NSRect, NSSize};
use raw_window_handle::{AppKitWindowHandle, WindowHandle};
use rs_meter_editor::{Editor, EditorSize, Session};
use std::{
    cell::RefCell,
    collections::HashMap,
    panic::catch_unwind,
    ptr::{NonNull, null_mut},
    sync::{LazyLock, Mutex},
};

static SESSIONS: LazyLock<Mutex<HashMap<usize, Session>>> = LazyLock::new(Mutex::default);

pub(super) fn register(unit: AudioUnit, session: Session) -> Status {
    SESSIONS
        .lock()
        .map_err(|_| BUSY)?
        .insert(unit.addr(), session);
    Ok(())
}

pub(super) fn unregister(unit: AudioUnit) -> Status {
    SESSIONS.lock().map_err(|_| BUSY)?.remove(&unit.addr());
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "Ask Foundation for the AU factory's owning bundle"
)]
pub(super) fn info() -> AudioUnitCocoaViewInfo {
    let factory = class!(RSMeterCocoaFactory);
    // SAFETY: factory.m defines the class in this loaded Audio Unit image.
    let bundle = unsafe { NSBundle::bundleForClass(factory) };
    let url = CFRetained::<CFURL>::from(&*bundle.bundleURL());
    let name = CFString::from_str(&factory.name().to_string_lossy());
    AudioUnitCocoaViewInfo {
        mCocoaAUViewBundleLocation: CFRetained::into_raw(url),
        mCocoaAUViewClass: [CFRetained::into_raw(name)],
    }
}

// The AudioUnit is only a registry key. Transfer one retained view to ARC,
// or return nil on failure without unwinding through the host.
#[expect(
    unsafe_code,
    reason = "Entry point for the bundled AUCocoaUIBase factory"
)]
#[unsafe(export_name = "rsMeterCreateCocoaView")]
extern "C" fn cocoa_view(unit: AudioUnit, preferred: NSSize) -> *mut NSView {
    let key = unit.addr();
    catch_unwind(|| create_view(key, preferred))
        .ok()
        .flatten()
        .map_or(null_mut(), Retained::into_raw)
}

struct ViewState {
    session: Session,
    editor: RefCell<Option<Editor>>,
}

define_class!(
    // SAFETY: NSView is confined to AppKit's main thread. objc2 owns the ivars.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "RSMeterHostView"]
    #[ivars = ViewState]
    struct RSMeterHostView;

    // SAFETY: Inherit NSObject's implementation.
    unsafe impl NSObjectProtocol for RSMeterHostView {}

    impl RSMeterHostView {
        // SAFETY: AppKit invokes this NSView override on the main thread.
        #[expect(unsafe_code, reason = "Attach to the native view after AppKit moves it")]
        #[unsafe(method(viewDidMoveToWindow))]
        fn did_move(&self) {
            // SAFETY: The selector and argument list match NSView.
            let () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            let state = self.ivars();
            if self.window().is_none() {
                drop(state.editor.take());
            } else if state.editor.borrow().is_none() {
                // A host may create and measure views it never attaches.
                // Remember only the frame of a view that entered a window.
                state.session.set_size(editor_size(self.frame().size));
                let raw = AppKitWindowHandle::new(NonNull::from(self).cast());
                // SAFETY: self owns the editor. Detach it before releasing the window.
                let handle = unsafe { WindowHandle::borrow_raw(raw.into()) };
                if let Ok(editor) = Editor::attach(&state.session, handle)
                    && editor.show()
                {
                    state.editor.replace(Some(editor));
                }
            }
        }

        // SAFETY: This matches the AppKit setFrameSize: signature.
        #[expect(unsafe_code, reason = "Forward frame changes to NSView")]
        #[unsafe(method(setFrameSize:))]
        fn resize(&self, size: NSSize) {
            // SAFETY: Invoke the NSView superclass before resizing its child.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            if let Some(editor) = self.ivars().editor.borrow().as_ref() {
                editor.resize(editor_size(size));
            }
        }
    }
);

fn editor_size(size: NSSize) -> EditorSize {
    EditorSize {
        width: size.width.round() as u32,
        height: size.height.round() as u32,
    }
    .constrained()
}

#[expect(
    unsafe_code,
    reason = "Initialize the AppKit view through its superclass"
)]
fn create_view(key: usize, preferred: NSSize) -> Option<Retained<NSView>> {
    let main = MainThreadMarker::new()?;
    let session = SESSIONS.lock().ok()?.get(&key)?.clone();
    let points = |size: EditorSize| NSSize::new(size.width.into(), size.height.into());
    let natural = EditorSize::default();
    let saved = session.size();
    let fitted = airwindows_au_core::opening_size(
        main,
        points(natural),
        preferred,
        (saved != natural).then(|| points(saved)),
    );
    let frame = NSRect::new(NSPoint::ZERO, points(editor_size(fitted)));
    let object = RSMeterHostView::alloc(main).set_ivars(ViewState {
        session,
        editor: RefCell::default(),
    });
    // SAFETY: The NSView subclass is newly allocated with initialized ivars.
    let view: Retained<RSMeterHostView> = unsafe { msg_send![super(object), initWithFrame: frame] };
    view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    Some(view.into_super())
}
