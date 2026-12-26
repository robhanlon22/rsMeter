//! The host may request the view before or after it creates the audio unit.
use crate::unit;
use airwindows_auv3_core::fail;
use atomic_refcell::AtomicRefCell;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
};
use objc2_app_kit::NSView;
use objc2_audio_toolbox::{self as au, AUAudioUnit, AUAudioUnitFactory, AudioComponentDescription};
use objc2_core_audio_kit::AUViewController;
use objc2_foundation::{
    NSBundle, NSError, NSExtensionRequestHandling, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSString,
};
use raw_window_handle::{AppKitWindowHandle, WindowHandle};
use rs_meter::Meter;
use rs_meter_editor::{Editor, EditorSize, Session};
use std::{cell::RefCell, ptr::NonNull};

pub(super) struct ControllerState {
    meter: AtomicRefCell<Option<Meter>>,
    session: Session,
    editor: RefCell<Option<Editor>>,
}

define_class!(
    // SAFETY: AUViewController is a main-thread-only NSViewController. Views
    // are created and detached on AppKit's thread. The factory only takes the
    // preallocated meter, independent of the view's lifetime.
    #[unsafe(super = AUViewController)]
    #[name = "RSMeterViewController"]
    #[ivars = ControllerState]
    pub(super) struct Controller;

    // SAFETY: Both protocols are inherited from AUViewController.
    unsafe impl NSObjectProtocol for Controller {}
    // SAFETY: The AUViewController superclass handles extension requests.
    unsafe impl NSExtensionRequestHandling for Controller {}

    // SAFETY: At most one audio unit per controller as required by Core Audio.
    unsafe impl AUAudioUnitFactory for Controller {
        #[expect(unsafe_code, reason = "Implement the AudioToolbox unit factory")]
        #[unsafe(method_id(createAudioUnitWithComponentDescription:error:))]
        fn create(
            &self,
            desc: AudioComponentDescription,
            error: *mut *mut NSError,
        ) -> Option<Retained<AUAudioUnit>> {
            let meter = self
                .ivars()
                .meter
                .try_borrow_mut()
                .ok()
                .and_then(|mut slot| slot.take());
            // SAFETY: The host supplies a description by value and a nullable
            // NSError output pointer, neither retained beyond creation.
            unsafe {
                if let Some(meter) = meter {
                    unit::make(desc, meter, error)
                } else {
                    fail(error, au::kAudioUnitErr_Initialized);
                    None
                }
            }
        }
    }

    impl Controller {
        #[expect(unsafe_code, reason = "Call the AppKit superclass initializer")]
        #[unsafe(method_id(initWithNibName:bundle:))]
        fn initialize(
            this: Allocated<Self>,
            name: Option<&NSString>,
            bundle: Option<&NSBundle>,
        ) -> Retained<Self> {
            let meter = Meter::default();
            let session = Session::new(meter.monitor());
            let this = this.set_ivars(ControllerState {
                meter: AtomicRefCell::new(Some(meter)),
                session,
                editor: RefCell::default(),
            });
            // SAFETY: Newly allocated NSViewController subclass, forwarded designated initializer.
            unsafe { msg_send![super(this), initWithNibName: name, bundle: bundle] }
        }

        #[unsafe(method(loadView))]
        fn load(&self) {
            let size = self.ivars().session.size();
            let size = NSSize::new(size.width.into(), size.height.into());
            let view =
                NSView::initWithFrame(NSView::alloc(self.mtm()), NSRect::new(NSPoint::ZERO, size));
            // AppKit infers a fixed window size from a controller's initial
            // frame unless the root view provides its own layout constraints.
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
            let (min, max) = (EditorSize::MIN, EditorSize::MAX);
            for (anchor, lower, upper) in [
                (view.widthAnchor(), min.width, max.width),
                (view.heightAnchor(), min.height, max.height),
            ] {
                anchor.constraintGreaterThanOrEqualToConstant(lower.into()).setActive(true);
                anchor.constraintLessThanOrEqualToConstant(upper.into()).setActive(true);
            }
            self.setView(&view);
            self.setPreferredContentSize(size);
        }

        #[expect(unsafe_code, reason = "Borrow the visible AppKit parent")]
        #[unsafe(method(viewDidAppear))]
        fn appear(&self) {
            // SAFETY: Forward the AppKit appearance notification to AUViewController.
            let () = unsafe { msg_send![super(self), viewDidAppear] };
            let state = self.ivars();
            if state.editor.borrow().is_none() {
                let parent = self.view();
                let raw = AppKitWindowHandle::new(NonNull::from(&*parent).cast());
                // SAFETY: Controller retains the parent until viewWillDisappear.
                let handle = unsafe { WindowHandle::borrow_raw(raw.into()) };
                if let Ok(editor) = Editor::attach(&state.session, handle)
                    && editor.show()
                {
                    state.editor.replace(Some(editor));
                }
            }
        }

        #[expect(unsafe_code, reason = "Forward native layout changes")]
        #[unsafe(method(viewDidLayout))]
        fn layout(&self) {
            // SAFETY: Forward the AppKit layout notification to AUViewController.
            let () = unsafe { msg_send![super(self), viewDidLayout] };
            let s = self.view().bounds().size;
            let size = EditorSize {
                width: s.width.round() as u32,
                height: s.height.round() as u32,
            }
            .constrained();
            let state = self.ivars();
            if let Some(editor) = state.editor.borrow().as_ref() {
                editor.resize(size);
            } else {
                state.session.set_size(size);
            }
        }

        #[expect(unsafe_code, reason = "Forward native visibility changes")]
        #[unsafe(method(viewWillDisappear))]
        fn disappear(&self) {
            drop(self.ivars().editor.take());
            // SAFETY: The child surface has already been released on this thread.
            let () = unsafe { msg_send![super(self), viewWillDisappear] };
        }
    }
);
