//! Host-owned callbacks and the negotiated AUv2 configuration.
use crate::{BUSY, Plugin, guard};
use airwindows_au_core::{Handler, Proc, Source};
use objc2_audio_toolbox as au;
use rs_meter::{Precision, Transport};
use std::{ffi::c_void, ptr::null_mut};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Format {
    pub(super) rate: f64,
    pub(super) precision: Precision,
}

pub(super) struct Setup {
    pub(super) formats: [Format; 2],
    pub(super) host: au::HostCallbackInfo,
    pub(super) max_frames: u32,
    pub(super) allocate: [bool; 2],
    pub(super) source: Source,
    pub(super) source_revision: u64,
    pub(super) notify: Vec<Handler>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            formats: [Format {
                rate: 44100.,
                precision: Precision::Single,
            }; 2],
            host: au::HostCallbackInfo {
                hostUserData: null_mut(),
                beatAndTempoProc: None,
                musicalTimeLocationProc: None,
                transportStateProc: None,
                transportStateProc2: None,
            },
            max_frames: 4096,
            allocate: [true; 2],
            source: Source::None,
            source_revision: 0,
            notify: Vec::new(),
        }
    }
}

impl Setup {
    pub(super) fn set_source(&mut self, source: Source) {
        self.source = source;
        self.source_revision = self.source_revision.wrapping_add(1);
    }
}

/// # Safety
/// The host retains the observer and its context until removal or close.
#[expect(
    unsafe_code,
    reason = "Store a host-owned render callback and its context"
)]
pub(super) unsafe extern "C" fn add_notify(
    unit: &Plugin,
    function: Option<Proc>,
    context: *mut c_void,
) -> i32 {
    guard(|| {
        let function = function.ok_or(au::kAudioUnitErr_InvalidParameter)?;
        unit.setup
            .try_borrow_mut()
            .map_err(|_| BUSY)?
            .notify
            .push(Handler { function, context });
        Ok(())
    })
}

pub(super) extern "C" fn remove_notify(
    unit: &Plugin,
    function: Option<Proc>,
    context: *mut c_void,
) -> i32 {
    guard(|| {
        let function = function.ok_or(au::kAudioUnitErr_InvalidParameter)?;
        unit.setup
            .try_borrow_mut()
            .map_err(|_| BUSY)?
            .notify
            .retain(|cb| cb.context != context || !std::ptr::fn_addr_eq(cb.function, function));
        Ok(())
    })
}

impl Setup {
    #[expect(unsafe_code, reason = "Read transport via the registered AU callbacks")]
    pub(super) fn transport(&self) -> Transport {
        let host = self.host;
        let mut playing = 0;
        let mut position = 0.;
        let mut recording = 0;
        let mut changed = 0;
        let mut cycling = 0;
        let mut start = 0.;
        let mut end = 0.;
        // SAFETY: Hosts keep registered callbacks and their context alive through
        // rendering. Each out parameter is a separate initialized local variable.
        let status = unsafe {
            if let Some(callback) = host.transportStateProc2 {
                callback(
                    host.hostUserData,
                    &mut playing,
                    &mut recording,
                    &mut changed,
                    &mut position,
                    &mut cycling,
                    &mut start,
                    &mut end,
                )
            } else if let Some(callback) = host.transportStateProc {
                callback(
                    host.hostUserData,
                    &mut playing,
                    &mut changed,
                    &mut position,
                    &mut cycling,
                    &mut start,
                    &mut end,
                )
            } else {
                return Transport::Free;
            }
        };
        if status != 0 {
            Transport::Free
        } else if playing != 0 {
            Transport::Playing
        } else if position > 0. {
            Transport::Stopped
        } else {
            Transport::Free
        }
    }
}
