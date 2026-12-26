//! Meter resource lifecycle. The shared AUv3 block validates and transfers
//! both planes, even when the host bypasses analysis.
mod host;

use airwindows_auv3_core::{Buffers, Internal, RenderBlock};
use atomic_refcell::AtomicRefCell;
use block2::DynBlock;
pub(super) use host::Host;
use objc2_audio_toolbox as au;
use rs_meter::{Meter, Precision, Transport};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

struct Engine {
    meter: Meter,
    storage: Option<Buffers>,
    host: Option<Host>,
}

struct Shared {
    engine: AtomicRefCell<Engine>,
    bypass: AtomicBool,
}

pub(super) struct Render {
    shared: Arc<Shared>,
    block: RenderBlock,
}

#[forbid(unsafe_code)]
impl Render {
    pub(super) fn new(meter: Meter) -> Self {
        let shared = Arc::new(Shared {
            engine: AtomicRefCell::new(Engine {
                meter,
                storage: None,
                host: None,
            }),
            bypass: AtomicBool::default(),
        });
        let state = Arc::clone(&shared);
        let block = RenderBlock::new(move |request| {
            let mut engine = state
                .engine
                .try_borrow_mut()
                .map_err(|_| au::kAudioUnitErr_CannotDoInCurrentContext)?;
            let Engine {
                meter,
                storage,
                host,
            } = &mut *engine;
            let buffers = storage.as_mut().ok_or(au::kAudioUnitErr_Uninitialized)?;
            let transport = (!state.bypass.load(Relaxed))
                .then(|| host.as_mut().map_or(Transport::Free, Host::state));
            request.process(buffers, |[left, right], _| {
                if let Some(transport) = transport {
                    meter.process_planar(transport, [left, right]);
                }
                Ok(())
            })
        });
        Self { shared, block }
    }

    pub(super) fn block(&self) -> *mut DynBlock<Internal> {
        self.block.as_ptr()
    }

    pub(super) fn bypass(&self) -> bool {
        self.shared.bypass.load(Relaxed)
    }
    pub(super) fn set_bypass(&self, value: bool) {
        self.shared.bypass.store(value, Relaxed);
    }

    pub(super) fn prepare(&self, rate: f64, max: u32, host: Option<Host>) -> bool {
        let Ok(mut engine) = self.shared.engine.try_borrow_mut() else {
            return false;
        };
        let Some(buffers) = Buffers::new(max, 2, 2) else {
            return false;
        };
        if engine.meter.prepare(rate, Precision::Single).is_err() {
            return false;
        }
        engine.host = host;
        engine.storage = Some(buffers);
        true
    }

    pub(super) fn reset(&self) {
        if let Ok(mut engine) = self.shared.engine.try_borrow_mut() {
            engine.meter.reset();
        }
    }

    pub(super) fn release(&self) {
        if let Ok(mut engine) = self.shared.engine.try_borrow_mut() {
            engine.storage = None;
            engine.host = None;
        }
    }
}

#[cfg(test)]
#[expect(
    unsafe_code,
    reason = "Exercise the AUv3 block with test host callbacks"
)]
mod tests;
