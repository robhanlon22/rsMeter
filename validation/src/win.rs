//! A native Win32 test parent with a message pump, independent of a DAW.
use anyhow::{Result, ensure};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, GW_CHILD, GetClientRect, GetWindow,
            IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WS_CLIPCHILDREN,
            WS_POPUP, WS_VISIBLE,
        },
    },
    core::w,
};

pub(super) struct Window(HWND);

impl Window {
    pub(super) const PLATFORM: vst3::Steinberg::FIDString = vst3::Steinberg::kPlatformTypeHWND;

    pub(super) fn new() -> Result<Self> {
        // SAFETY: The built-in static class needs no registration. Its title
        // and class are NUL-terminated strings. Drop closes it on this thread.
        let handle = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                w!("rsMeter verification"),
                WS_VISIBLE | WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                640,
                360,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        ensure!(
            !handle.is_null(),
            "creating host window: {}",
            std::io::Error::last_os_error()
        );
        Ok(Self(handle))
    }

    pub(super) fn ptr(&self) -> *mut c_void {
        self.0
    }

    pub(super) fn clap(&self) -> clack_extensions::gui::Window<'static, '_> {
        // SAFETY: The test owns the HWND until after CLAP editor destruction.
        unsafe { clack_extensions::gui::Window::from_win32_hwnd(self.0) }
    }

    pub(super) fn verify_child(&self) -> Result<()> {
        self.wait_for_child(true)
    }

    pub(super) fn detached(&self) -> Result<()> {
        self.wait_for_child(false)
    }

    fn wait_for_child(&self, attached: bool) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            // SAFETY: Dispatch only messages from this test thread's queue. The
            // parent remains live and GetClientRect writes one RECT on success.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let child = GetWindow(self.0, GW_CHILD);
                if child.is_null() && !attached {
                    return Ok(());
                }
                if !child.is_null() && attached && IsWindowVisible(child) != 0 {
                    let mut rect = RECT::default();
                    ensure!(GetClientRect(child, &mut rect) != 0);
                    if (rect.right, rect.bottom) == (640, 360) {
                        return Ok(());
                    }
                }
            }
            ensure!(
                Instant::now() < deadline,
                "unexpected Win32 editor state, expected attached={attached}"
            );
            thread::sleep(Duration::from_millis(16));
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: This is the same thread that created and owns the host window.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
