//! Exercise the registered AUv3 controller and AudioToolbox's actual public render block.
#[cfg(target_os = "macos")]
#[path = "../../validation/src/input.rs"]
mod input;

#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Host the AUv3 controller in AppKit")]
fn main() -> anyhow::Result<()> {
    use airwindows_host_kit::Window;
    use anyhow::{Context, ensure};
    use objc2::{MainThreadMarker, msg_send, rc::Retained};
    use objc2_app_kit::NSApplication;
    use objc2_audio_toolbox::{AUAudioUnitFactory, AudioComponentDescription};
    use objc2_core_audio_kit::AUViewController;
    use objc2_foundation::NSSize;

    let window = if std::env::args().any(|arg| arg == "--headless") {
        let main = MainThreadMarker::new().context("main thread")?;
        NSApplication::sharedApplication(main).finishLaunching();
        None
    } else {
        Some(Window::new(640, 360)?)
    };
    let class = rs_meter_auv3::register();
    // SAFETY: Principal class inherits AUViewController, and new returns a retained instance.
    let controller: Retained<AUViewController> = unsafe { msg_send![class, new] };
    // A host can request the view before the unit and reopen it after processing.
    if let Some(window) = &window {
        window.set_controller(Some(&controller));
        window.verify(&controller.view())?;
    }
    let desc = AudioComponentDescription {
        componentType: u32::from_be_bytes(*b"aufx"),
        componentSubType: u32::from_be_bytes(
            *rs_meter::AUV3_SUBTYPE
                .as_bytes()
                .as_array()
                .context("subtype")?,
        ),
        componentManufacturer: u32::from_be_bytes(
            *rs_meter::AU_MANUFACTURER
                .as_bytes()
                .as_array()
                .context("manufacturer")?,
        ),
        componentFlags: 0,
        componentFlagsMask: 0,
    };
    // SAFETY: The registered principal class conforms to AUAudioUnitFactory.
    let factory = unsafe {
        &*(std::ptr::from_ref(&*controller)
            .cast::<objc2::runtime::ProtocolObject<dyn AUAudioUnitFactory>>())
    };
    // SAFETY: Invoke the factory once and keep both objects alive.
    let unit = unsafe { factory.createAudioUnitWithComponentDescription_error(desc) }
        .map_err(|e| anyhow::anyhow!("AUv3 creation {e:?}"))?;
    // SAFETY: The factory returned an initialized unit. The capability array
    // contains input and output channel counts in consecutive pairs.
    let channels = unsafe { unit.channelCapabilities() }.context("missing channel capabilities")?;
    ensure!(
        channels.count() == 2
            && channels.objectAtIndex(0).intValue() == 2
            && channels.objectAtIndex(1).intValue() == 2,
        "AUv3 must advertise only the stereo pair"
    );
    // SAFETY: The unit has been initialized. Neither call changes its state.
    unsafe {
        let current = unit.currentPreset().context("missing default preset")?;
        ensure!(current.number() == 0 && current.name().to_string() == rs_meter::PROGRAM);
        let factory = unit.factoryPresets().context("missing factory preset")?;
        ensure!(factory.count() == 1 && factory.objectAtIndex(0).number() == current.number());
    }
    for &rate in input::RATES {
        check(&unit, rate)?;
    }
    let Some(window) = window else {
        println!("AUv3 factory, format and render checks passed.");
        return Ok(());
    };
    let view = controller.view();
    // AppKit constrains the window to the controller's preferred size.
    // A window-only request can leave both views at the old dimensions.
    let requested = NSSize::new(480., 315.);
    controller.setPreferredContentSize(requested);
    window.resize(requested.width, requested.height);
    window.verify(&view)?;
    ensure!(
        view.bounds().size == requested,
        "requested {requested:?}, received {:?}",
        view.bounds().size
    );
    window.set_controller(None);
    ensure!(view.subviews().is_empty(), "orphaned AUv3 editor");
    window.set_controller(Some(&controller));
    window.verify(&view)?;
    window.set_controller(None);
    ensure!(view.subviews().is_empty(), "orphaned AUv3 editor on reopen");
    println!(
        "AUv3 controller, editor, resize, reopen and public render block passed at {} rates (planar f32).",
        input::RATES.len()
    );
    Ok(())
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Run AudioToolbox render and resource checks")]
fn check(unit: &objc2_audio_toolbox::AUAudioUnit, rate: f64) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use block2::RcBlock;
    use input::N;
    use objc2::{AnyThread, msg_send, rc::Retained};
    use objc2_audio_toolbox::AudioUnitRenderActionFlags as Flags;
    use objc2_avf_audio::AVAudioFormat;
    use objc2_core_audio_types::{
        AudioBuffer, AudioBufferList, AudioTimeStamp, AudioTimeStampFlags,
    };
    use objc2_foundation::NSError;
    use std::ptr::{NonNull, null_mut};

    let samples = input::samples().map(|ch| ch.map(|v| v as f32));
    // SAFETY: Change bus formats before allocating resources. AVAudioFormat is a
    // cross-framework type, so the bindings omit the bus setter.
    unsafe {
        let fmt = AVAudioFormat::initStandardFormatWithSampleRate_channels(
            AVAudioFormat::alloc(),
            rate,
            2,
        )
        .context("creating format")?;
        for buses in [unit.inputBusses(), unit.outputBusses()] {
            let bus = buses.objectAtIndexedSubscript(0);
            let result: Result<(), Retained<NSError>> =
                msg_send![&*bus, setFormat: &*fmt, error: _];
            result.map_err(|e| anyhow::anyhow!("setting {rate} Hz format: {e:?}"))?;
        }
    }
    let bytes = (N * size_of::<f32>()) as u32;
    #[repr(C)]
    struct Stereo {
        count: u32,
        buffers: [AudioBuffer; 2],
    }
    let pull = RcBlock::new(
        move |_: NonNull<Flags>,
              time: NonNull<AudioTimeStamp>,
              n: u32,
              _: isize,
              data: NonNull<AudioBufferList>| {
            // SAFETY: The unit supplies two preallocated planes matching the negotiated format.
            let list = unsafe { data.cast::<Stereo>().as_mut() };
            if n as usize != N || list.count != 2 {
                return -50;
            }
            // Exercise both normal and crossed planes with loaned buffers,
            // host buffers and bypass. The logical stereo pair stays the same.
            // SAFETY: The host below sets a valid sample time for every pull.
            if unsafe { time.as_ref().mSampleTime } >= (4 * N) as f64 {
                list.buffers.swap(0, 1);
            }
            for (buffer, src) in list.buffers.iter_mut().zip(&samples) {
                if buffer.mData.is_null() || buffer.mDataByteSize < bytes {
                    return -50;
                }
                // SAFETY: The destination is writable for N samples on this synchronous pull.
                unsafe {
                    buffer
                        .mData
                        .cast::<f32>()
                        .copy_from_nonoverlapping(src.as_ptr(), N);
                }
            }
            0_i32
        },
    );
    // SAFETY: Keep the unit, storage and input block alive during synchronous
    // calls to the framework's public render block. Release after the last call.
    unsafe {
        unit.setMaximumFramesToRender(N as u32);
        unit.allocateRenderResourcesAndReturnError()
            .map_err(|e| anyhow::anyhow!("allocation {rate} Hz: {e:?}"))?;
        let render = unit
            .renderBlock()
            .as_ref()
            .context("no public render block")?;
        let mut flags = Flags::empty();
        let mut time: AudioTimeStamp = std::mem::zeroed();
        time.mFlags = AudioTimeStampFlags::SampleTimeValid;
        for i in 0..8 {
            unit.setShouldBypassEffect(i >= 6);
            time.mSampleTime = (i * N) as f64;
            let mut dest = [[0_f32; N]; 2];
            let mut buffers = Stereo {
                count: 2,
                buffers: dest.each_mut().map(|b| AudioBuffer {
                    mNumberChannels: 1,
                    mDataByteSize: bytes,
                    mData: if i % 2 == 0 {
                        null_mut()
                    } else {
                        b.as_mut_ptr().cast()
                    },
                }),
            };
            let mut status = -1;
            let allocations = allocation_counter::measure(|| {
                status = render.call((
                    NonNull::from(&mut flags),
                    NonNull::from(&mut time),
                    N as u32,
                    0,
                    NonNull::from(&mut buffers).cast(),
                    RcBlock::as_ptr(&pull),
                ));
            });
            ensure!(status == 0, "AUv3 render failed with {status}");
            ensure!(
                allocations.count_total == 0,
                "Rust allocation during AUv3 render"
            );
            for (b, expected) in buffers.buffers.iter().zip(&samples) {
                ensure!(!b.mData.is_null() && b.mDataByteSize == bytes);
                let output = std::slice::from_raw_parts(b.mData.cast::<f32>(), N);
                ensure!(
                    output
                        .iter()
                        .zip(expected)
                        .all(|(&l, &r)| l.to_bits() == r.to_bits()),
                    "output mismatch at {rate} Hz"
                );
            }
        }
        unit.setShouldBypassEffect(false);
        unit.reset();
        unit.deallocateRenderResources();
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
