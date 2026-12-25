//! Safe AUv3 resource lifecycle. Native callbacks and their pointer contracts
//! are private to the block and host modules.
mod block;
mod host;

use atomic_refcell::AtomicRefCell;
pub(super) use block::Internal;
use block2::{DynBlock, RcBlock};
pub(super) use host::Host;
use rs_meter::{Meter, Precision};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

struct Engine {
    meter: Meter,
    storage: Option<[Vec<f32>; 2]>,
    host: Option<Host>,
}

struct Shared {
    engine: AtomicRefCell<Engine>,
    bypass: AtomicBool,
}

pub(super) struct Render {
    shared: Arc<Shared>,
    block: RcBlock<Internal>,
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
        let block = block::make(Arc::clone(&shared));
        Self { shared, block }
    }

    pub(super) fn block(&self) -> *mut DynBlock<Internal> {
        RcBlock::as_ptr(&self.block)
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
        if !(1..=1_048_576).contains(&max) {
            return false;
        }
        if engine.meter.prepare(rate, Precision::Single).is_err() {
            return false;
        }
        engine.host = host;
        engine.storage = Some(std::array::from_fn(|_| vec![0.; max as usize]));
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
