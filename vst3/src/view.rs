//! GPUI view in the host's native parent. VST3 delivers all view calls on the UI thread.
use raw_window_handle::{RawWindowHandle, WindowHandle};
use rs_meter_editor::{Editor, EditorSize, Session};
use std::{
    cell::RefCell,
    ffi::{CStr, c_void},
    ptr,
};
use vst3::{
    Class, ComPtr, ComWrapper,
    Steinberg::{
        FIDString, IPlugFrame, IPlugView, IPlugViewTrait, TBool, ViewRect, kInvalidArgument,
        kResultFalse, kResultOk, tresult,
    },
};

pub(super) fn create(session: Session) -> *mut IPlugView {
    ComWrapper::new(View {
        session,
        editor: RefCell::default(),
    })
    .to_com_ptr::<IPlugView>()
    .map_or(ptr::null_mut(), ComPtr::into_raw)
}

struct View {
    session: Session,
    editor: RefCell<Option<Editor>>,
}

impl Class for View {
    type Interfaces = (IPlugView,);
}

fn raw(parent: *mut c_void) -> Option<RawWindowHandle> {
    if parent.is_null() {
        return None;
    }
    #[cfg(target_os = "macos")]
    return Some(raw_window_handle::AppKitWindowHandle::new(ptr::NonNull::new(parent)?).into());
    #[cfg(windows)]
    return Some(
        raw_window_handle::Win32WindowHandle::new(std::num::NonZeroIsize::new(parent as isize)?)
            .into(),
    );
    #[cfg(target_os = "linux")]
    return Some(raw_window_handle::XlibWindowHandle::new(parent as _).into());
}

unsafe fn supported(platform: FIDString) -> bool {
    #[cfg(target_os = "macos")]
    let expected = c"NSView";
    #[cfg(windows)]
    let expected = c"HWND";
    #[cfg(target_os = "linux")]
    let expected = c"X11EmbedWindowID";
    // SAFETY: Caller supplies a terminated platform string or null.
    !platform.is_null() && unsafe { CStr::from_ptr(platform) == expected }
}

fn size(rect: &ViewRect) -> EditorSize {
    EditorSize {
        width: rect.right.saturating_sub(rect.left).max(0) as u32,
        height: rect.bottom.saturating_sub(rect.top).max(0) as u32,
    }
}

impl IPlugViewTrait for View {
    unsafe fn isPlatformTypeSupported(&self, platform: FIDString) -> tresult {
        // SAFETY: VST3 supplies a terminated platform string.
        if unsafe { supported(platform) } {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn attached(&self, parent: *mut c_void, platform: FIDString) -> tresult {
        // SAFETY: VST3 supplies a terminated platform string.
        if !unsafe { supported(platform) } || self.editor.borrow().is_some() {
            return kResultFalse;
        }
        let Some(parent) = raw(parent) else {
            return kInvalidArgument;
        };
        // SAFETY: VST3 keeps the typed parent alive until removed().
        let handle = unsafe { WindowHandle::borrow_raw(parent) };
        let Ok(editor) = Editor::attach(&self.session, handle) else {
            return kResultFalse;
        };
        if !editor.show() {
            return kResultFalse;
        }
        self.editor.replace(Some(editor));
        kResultOk
    }

    unsafe fn removed(&self) -> tresult {
        let editor = self.editor.take();
        drop(editor);
        kResultOk
    }

    unsafe fn onWheel(&self, _: f32) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyDown(&self, _: u16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyUp(&self, _: u16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
    unsafe fn onFocus(&self, _: TBool) -> tresult {
        kResultOk
    }
    unsafe fn setFrame(&self, _: *mut IPlugFrame) -> tresult {
        kResultOk
    }
    unsafe fn canResize(&self) -> tresult {
        kResultOk
    }

    unsafe fn getSize(&self, rect: *mut ViewRect) -> tresult {
        if rect.is_null() {
            return kInvalidArgument;
        }
        let size = self.session.size();
        // SAFETY: Host output slot is writable and may be uninitialized.
        unsafe {
            rect.write(ViewRect {
                left: 0,
                top: 0,
                right: size.width as i32,
                bottom: size.height as i32,
            })
        };
        kResultOk
    }

    unsafe fn onSize(&self, rect: *mut ViewRect) -> tresult {
        // SAFETY: The host lends an initialized ViewRect for the call.
        let Some(rect) = (unsafe { rect.as_ref() }) else {
            return kInvalidArgument;
        };
        let size = size(rect);
        if size != size.constrained() {
            return kResultFalse;
        }
        if let Some(editor) = self.editor.borrow().as_ref() {
            if !editor.resize(size) {
                return kResultFalse;
            }
        } else {
            self.session.set_size(size);
        }
        kResultOk
    }

    unsafe fn checkSizeConstraint(&self, rect: *mut ViewRect) -> tresult {
        // SAFETY: The host lends a writable, initialized ViewRect for the call.
        let Some(rect) = (unsafe { rect.as_mut() }) else {
            return kInvalidArgument;
        };
        let size = size(rect).constrained();
        rect.right = rect.left.saturating_add(size.width as i32);
        rect.bottom = rect.top.saturating_add(size.height as i32);
        kResultOk
    }
}
