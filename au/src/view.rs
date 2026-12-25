//! AUv2 Cocoa view factory. The registry connects the opaque AudioUnit passed
//! by AppKit to a read-only session. It is never used by a render selector.
use crate::{BUSY, Status};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_audio_toolbox::{self as au, AUCocoaUIBase, AudioUnit, AudioUnitCocoaViewInfo};
use objc2_core_foundation::{CFRetained, CFString, CFURL};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{AppKitWindowHandle, WindowHandle};
use rs_meter_editor::{Editor, EditorSize, Session};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, OsStr},
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::NonNull,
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
    reason = "Locate the image containing the AU factory via dladdr"
)]
pub(super) fn info() -> Result<AudioUnitCocoaViewInfo, i32> {
    // A runtime-registered class need not have an NSBundle. Resolve the Mach-O
    // image containing our own factory, independent of the host's application.
    let mut image = MaybeUninit::uninit();
    // SAFETY: factory is a live symbol in this image and image is writable.
    if unsafe { libc::dladdr(crate::factory as *const _, image.as_mut_ptr()) } == 0 {
        return Err(au::kAudioUnitErr_InvalidProperty);
    }
    // SAFETY: dladdr succeeded and the image remains loaded for this call.
    let path = unsafe { CStr::from_ptr(image.assume_init().dli_fname) };
    let bundle = Path::new(OsStr::from_bytes(path.to_bytes()))
        .ancestors()
        .nth(3)
        .and_then(CFURL::from_directory_path)
        .ok_or(au::kAudioUnitErr_InvalidPropertyValue)?;
    let class = CFString::from_str(&RSMeterCocoaFactory::class().name().to_string_lossy());
    Ok(AudioUnitCocoaViewInfo {
        mCocoaAUViewBundleLocation: CFRetained::into_raw(bundle),
        mCocoaAUViewClass: [CFRetained::into_raw(class)],
    })
}

define_class!(
    // SAFETY: NSObject has no subclass requirements. Use a module-specific
    // class name so other plug-ins can coexist in the same host.
    #[unsafe(super = NSObject)]
    #[name = "RSMeterCocoaFactory"]
    struct RSMeterCocoaFactory;

    // SAFETY: NSObject implements the base protocol.
    unsafe impl NSObjectProtocol for RSMeterCocoaFactory {
        #[unsafe(method_id(description))]
        fn description(&self) -> Retained<NSString> {
            NSString::from_str(rs_meter::NAME)
        }
    }

    // SAFETY: The AU Cocoa protocol defines interfaceVersion and the view
    // factory method below. Version zero is the current Cocoa AU interface.
    unsafe impl AUCocoaUIBase for RSMeterCocoaFactory {
        #[unsafe(method(interfaceVersion))]
        fn interface_version(&self) -> u32 {
            0
        }
    }

    impl RSMeterCocoaFactory {
        // SAFETY: The selector takes an AudioUnit and NSSize by value and returns
        // an autoreleased NSView. objc2 manages the return's ownership.
        #[unsafe(method_id(uiViewForAudioUnit:withSize:))]
        fn view(&self, unit: AudioUnit, _: NSSize) -> Option<Retained<NSView>> {
            create_view(unit)
        }
    }
);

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
            let size = EditorSize {
                width: size.width.round() as u32,
                height: size.height.round() as u32,
            }
            .constrained();
            let state = self.ivars();
            if let Some(editor) = state.editor.borrow().as_ref() {
                editor.resize(size);
            } else {
                state.session.set_size(size);
            }
        }
    }
);

#[expect(
    unsafe_code,
    reason = "Initialize the AppKit view through its superclass"
)]
fn create_view(unit: AudioUnit) -> Option<Retained<NSView>> {
    let main = MainThreadMarker::new()?;
    let session = SESSIONS.lock().ok()?.get(&unit.addr())?.clone();
    let size = session.size();
    let frame = NSRect::new(
        NSPoint::ZERO,
        NSSize::new(size.width.into(), size.height.into()),
    );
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
