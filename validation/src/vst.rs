//! Dynamically load the VST3 binary and instantiate the component as a DAW does.
use crate::{BUILD, N, NAME, RATES, VENDOR, samples};
use airwindows_host_kit::Module;
use anyhow::{Context, Result, ensure};
use std::{ffi::CStr, mem::MaybeUninit, path::Path, ptr::null_mut};
use vst3::Steinberg::int32;
use vst3::{
    ComPtr, Interface,
    Steinberg::{
        IPlugViewTrait, IPluginBaseTrait, IPluginFactory2, IPluginFactory2Trait,
        IPluginFactoryTrait, PClassInfo, PClassInfo2, PFactoryInfo, ViewRect,
        Vst::{
            AudioBusBuffers, AudioBusBuffers__type0, IAudioProcessor, IAudioProcessorTrait,
            IComponent, IComponentTrait, IEditController, IEditControllerTrait, ProcessData,
            ProcessSetup,
            SymbolicSampleSizes_::{kSample32, kSample64},
            ViewType,
        },
        kInvalidArgument, kNoInterface, kResultFalse, kResultOk,
    },
};

pub(super) fn check(path: &Path, gui: bool) -> Result<()> {
    // SAFETY: Only load this workspace's trusted VST3. Drop every queried
    // interface before closing the module, including on error returns.
    let module = unsafe { Module::load(path) }?;
    #[cfg(windows)]
    airwindows_host_kit::verify_mapping(path, true)?;
    let factory = module.factory();
    let mut info = MaybeUninit::<PClassInfo>::uninit();
    // SAFETY: The trusted module is loaded and the factory and its outputs
    // remain alive until every dependent view and component is released.
    unsafe {
        let mut vendor = MaybeUninit::<PFactoryInfo>::uninit();
        ensure!(factory.getFactoryInfo(vendor.as_mut_ptr()) == kResultOk);
        let vendor = vendor.assume_init();
        ensure!(CStr::from_ptr(vendor.vendor.as_ptr()).to_str()? == VENDOR);
        ensure!(CStr::from_ptr(vendor.url.as_ptr()).to_str()? == env!("CARGO_PKG_REPOSITORY"));
        ensure!(factory.countClasses() == 1);
        ensure!(factory.getClassInfo(1, info.as_mut_ptr()) == kInvalidArgument);
        ensure!(factory.getClassInfo(0, info.as_mut_ptr()) == kResultOk);
        let info = info.assume_init();
        ensure!(info.cid == vst3::uid(0x72734157, 0x70726f63, 0xa5aeaad8, 0x38fe962c));
        ensure!(CStr::from_ptr(info.name.as_ptr()).to_str()? == NAME);
        let factory2 = factory
            .cast::<IPluginFactory2>()
            .context("missing factory version 2")?;
        let mut detail = MaybeUninit::<PClassInfo2>::uninit();
        ensure!(factory2.getClassInfo2(0, detail.as_mut_ptr()) == kResultOk);
        let detail = detail.assume_init();
        ensure!(detail.cid == info.cid);
        ensure!(CStr::from_ptr(detail.category.as_ptr()).to_bytes() == b"Audio Module Class");
        ensure!(CStr::from_ptr(detail.subCategories.as_ptr()).to_bytes() == b"Fx|Analyzer");
        ensure!(CStr::from_ptr(detail.vendor.as_ptr()).to_str()? == VENDOR);
        ensure!(CStr::from_ptr(detail.version.as_ptr()).to_str()? == BUILD);
        // Meter exposes its controller only through the processor's COM object.
        // A separate rsAWctrl class would change discovery and session identity.
        let controller_id = vst3::uid(0x72734157, 0x6374726c, 0xa5aeaad8, 0x38fe962c);
        let mut raw = std::ptr::dangling_mut();
        ensure!(
            factory.createInstance(
                controller_id.as_ptr(),
                IEditController::IID.as_ptr().cast(),
                &mut raw
            ) == kNoInterface
                && raw.is_null()
        );
        ensure!(
            factory.createInstance(info.cid.as_ptr(), IComponent::IID.as_ptr().cast(), &mut raw)
                == kResultOk
        );
        let component = ComPtr::from_raw(raw.cast::<IComponent>()).context("no component")?;
        ensure!(component.initialize(null_mut()) == kResultOk);
        let controller = component
            .cast::<IEditController>()
            .context("missing edit controller")?;
        ensure!(controller.getParameterCount() == 0);
        let processor = component
            .cast::<IAudioProcessor>()
            .context("missing processor")?;
        ensure!(processor.getLatencySamples() == 0 && processor.getTailSamples() == 0);
        for &rate in RATES {
            for double in [false, true] {
                process(&component, &processor, rate, double)?;
            }
        }
        let view = ComPtr::from_raw(controller.createView(ViewType::kEditor))
            .context("missing VST3 view")?;
        ensure!(view.isPlatformTypeSupported(crate::Window::PLATFORM) == kResultOk);
        ensure!(view.isPlatformTypeSupported(c"UnknownView".as_ptr()) == kResultFalse);
        ensure!(view.canResize() == kResultOk);
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: 640,
            bottom: 360,
        };
        ensure!(view.checkSizeConstraint(&mut rect) == kResultOk);
        ensure!(view.onSize(&mut rect) == kResultOk);
        ensure!(view.getSize(&mut rect) == kResultOk && rect.right == 640 && rect.bottom == 360);
        if gui {
            let mut parent = crate::editor_parent()?;
            for rate in [44100., 192000.] {
                ensure!(view.attached(parent.ptr(), crate::Window::PLATFORM) == kResultOk);
                parent.verify_child()?;
                #[cfg(target_os = "linux")]
                if rate == 44100. {
                    crate::verify_controls(&parent)?;
                }
                #[cfg(target_os = "linux")]
                let before = parent.plot(crate::PLOT)?;
                process(&component, &processor, rate, false)?;
                #[cfg(target_os = "linux")]
                parent.verify_update(crate::PLOT, &before)?;
                for (width, height) in crate::RESIZES {
                    rect.right = width.into();
                    rect.bottom = height.into();
                    ensure!(view.onSize(&mut rect) == kResultOk);
                    parent.resize_and_verify(width, height)?;
                    ensure!(view.getSize(&mut rect) == kResultOk);
                    ensure!(rect.right == i32::from(width) && rect.bottom == i32::from(height));
                }
                ensure!(view.removed() == kResultOk);
                parent.detached()?;
            }
        }
        drop(view);
        ensure!(component.terminate() == kResultOk);
    }
    ensure!(module.close());
    println!(
        "VST3 passed at {} rates in both precisions. Window checks {gui}",
        RATES.len()
    );
    Ok(())
}

fn process(
    component: &ComPtr<IComponent>,
    processor: &ComPtr<IAudioProcessor>,
    rate: f64,
    double: bool,
) -> Result<()> {
    let code = if double { kSample64 } else { kSample32 } as int32;
    let mut setup = ProcessSetup {
        processMode: 0,
        symbolicSampleSize: code,
        maxSamplesPerBlock: N as i32,
        sampleRate: rate,
    };
    let mut f64_samples = samples();
    let mut f32_samples = f64_samples.map(|c| c.map(|s| s as f32));
    let mut c64 = f64_samples.each_mut().map(|c| c.as_mut_ptr());
    let mut c32 = f32_samples.each_mut().map(|c| c.as_mut_ptr());
    let channels = if double {
        AudioBusBuffers__type0 {
            channelBuffers64: c64.as_mut_ptr(),
        }
    } else {
        AudioBusBuffers__type0 {
            channelBuffers32: c32.as_mut_ptr(),
        }
    };
    let mut src = AudioBusBuffers {
        numChannels: 2,
        silenceFlags: 0,
        __field0: channels,
    };
    let mut dst = src;
    // SAFETY: This C struct contains only integers and nullable pointers.
    let mut data: ProcessData = unsafe { std::mem::zeroed() };
    data.numInputs = 1;
    data.numOutputs = 1;
    data.inputs = &mut src;
    data.outputs = &mut dst;
    data.numSamples = N as i32;
    data.symbolicSampleSize = code;
    // SAFETY: All local data including both in-place stereo arrays remains
    // valid for N samples through deactivation.
    unsafe {
        ensure!(processor.setupProcessing(&mut setup) == kResultOk);
        ensure!(component.setActive(1) == kResultOk);
        ensure!(processor.setProcessing(1) == kResultOk);
        ensure!(processor.process(&mut data) == kResultOk);
        ensure!(processor.setProcessing(0) == kResultOk);
        ensure!(component.setActive(0) == kResultOk);
    }
    if double {
        ensure!(f64_samples.map(|c| c.map(f64::to_bits)) == samples().map(|c| c.map(f64::to_bits)));
    } else {
        ensure!(
            f32_samples.map(|c| c.map(f32::to_bits))
                == samples().map(|c| c.map(|s| (s as f32).to_bits()))
        );
    }
    Ok(())
}
