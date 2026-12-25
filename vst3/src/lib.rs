//! VST3 single-component effect. A controller queried from the component can
//! create any number of views of its meter without messaging the render thread.
mod audio;
mod component;
mod view;

use airwindows_vst3_core::Product;
use component::Component;
use rs_meter::{KEY, NAME, VENDOR};
use vst3::{
    ComWrapper,
    Steinberg::{FUnknown, IPluginFactory},
};

fn factory() -> *mut IPluginFactory {
    Product {
        key: KEY.to_be_bytes(),
        name: NAME,
        vendor: VENDOR,
        url: env!("CARGO_PKG_REPOSITORY"),
        version: env!("CARGO_PKG_VERSION_MAJOR"),
        subcategories: "Fx|Analyzer",
    }
    .single(|| ComWrapper::new(Component::new()).to_com_ptr::<FUnknown>())
}

airwindows_vst3_core::export!(factory);
