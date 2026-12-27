//! Process-local Core Audio registration. Does not install or rescan units.
use crate::{N, RATES, samples};
use anyhow::{Context, Result, ensure};
use libloading::Library;
use objc2::{msg_send, rc::Retained, runtime::AnyClass};
use objc2_app_kit::NSView;
use objc2_audio_toolbox::{
    self as au, AudioComponentDescription, AudioUnit, AudioUnitCocoaViewInfo,
    AudioUnitRenderActionFlags,
};
use objc2_core_audio_types::{
    AudioBuffer, AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags,
    kAudioFormatFlagIsNonInterleaved, kAudioFormatFlagsNativeFloatPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_foundation::{NSBundle, NSObject, NSSize};
use std::{
    mem::MaybeUninit,
    path::Path,
    ptr::{NonNull, null_mut},
};

fn ok(status: i32, action: &str) -> Result<()> {
    ensure!(status == 0, "{action} returned OSStatus {status}");
    Ok(())
}

struct Unit(AudioUnit);

impl Drop for Unit {
    fn drop(&mut self) {
        // SAFETY: Own the sole instance handle. The component stays registered.
        unsafe {
            au::AudioComponentInstanceDispose(self.0);
        }
    }
}

impl Unit {
    fn open(path: &Path) -> Result<Self> {
        // SAFETY: Only load this workspace's trusted local AU. Its factory has
        // the exact AudioComponentFactoryFunction signature from the SDK.
        let library = unsafe { Library::new(path) }?;
        // SAFETY: Our library is mapped for the lifetime of the registration.
        let factory =
            unsafe { library.get::<au::AudioComponentFactoryFunction>(b"rsMeterFactory") }?
                .context("no factory")?;
        let mut description = AudioComponentDescription {
            componentType: u32::from_be_bytes(*b"aufx"),
            componentSubType: u32::from_be_bytes(*b"EOMK"),
            componentManufacturer: u32::from_be_bytes(*b"rsAw"),
            componentFlags: 0,
            componentFlagsMask: 0,
        };
        let version = u32::from(crate::BUILD.parse::<u16>()?) << 16;
        // SAFETY: Core Audio copies the description and retains the factory.
        let component = unsafe {
            au::AudioComponentRegister(
                NonNull::from(&mut description),
                &CFString::from_str("rsAirwindows: rsMeter"),
                version,
                Some(factory),
            )
        };
        ensure!(!component.is_null(), "AudioComponentRegister");
        // The SDK has no process-local unregister. Keep the code loaded until exit.
        std::mem::forget(library);
        let mut unit = null_mut();
        ok(
            // SAFETY: Live component and writable output slot.
            unsafe { au::AudioComponentInstanceNew(component, NonNull::from(&mut unit)) },
            "AudioComponentInstanceNew",
        )?;
        ensure!(!unit.is_null());
        Ok(Self(unit))
    }

    unsafe fn get<T>(&self, property: u32) -> Result<T> {
        let mut value = MaybeUninit::<T>::uninit();
        let mut size = size_of::<T>() as u32;
        ok(
            // SAFETY: Callers supply the matching SDK type. Both outputs live through the call.
            unsafe {
                au::AudioUnitGetProperty(
                    self.0,
                    property,
                    0,
                    0,
                    NonNull::from(&mut value).cast(),
                    NonNull::from(&mut size),
                )
            },
            "AudioUnitGetProperty",
        )?;
        ensure!(size as usize == size_of::<T>());
        // SAFETY: A successful read initialized exactly one value.
        Ok(unsafe { value.assume_init() })
    }

    unsafe fn set<T>(&self, property: u32, scope: u32, value: &T) -> Result<()> {
        ok(
            // SAFETY: This method only receives an initialized, matching SDK property type.
            unsafe {
                au::AudioUnitSetProperty(
                    self.0,
                    property,
                    scope,
                    0,
                    std::ptr::from_ref(value).cast(),
                    size_of_val(value) as u32,
                )
            },
            "AudioUnitSetProperty",
        )
    }

    fn render<T: Copy>(&self, rate: f64, mut samples: [[T; N]; 2]) -> Result<[[T; N]; 2]> {
        #[repr(C)]
        struct List {
            count: u32,
            buffers: [AudioBuffer; 2],
        }
        let width = size_of::<T>() as u32;
        let format = AudioStreamBasicDescription {
            mSampleRate: rate,
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagsNativeFloatPacked | kAudioFormatFlagIsNonInterleaved,
            mBytesPerPacket: width,
            mFramesPerPacket: 1,
            mBytesPerFrame: width,
            mChannelsPerFrame: 2,
            mBitsPerChannel: width * 8,
            mReserved: 0,
        };
        let mono = AudioStreamBasicDescription {
            mChannelsPerFrame: 1,
            ..format
        };
        let mut list = List {
            count: 2,
            buffers: samples.each_mut().map(|c| AudioBuffer {
                mNumberChannels: 1,
                mDataByteSize: width * N as u32,
                mData: c.as_mut_ptr().cast(),
            }),
        };
        let mut flags = AudioUnitRenderActionFlags::empty();
        // SAFETY: The SDK timestamp contains only numeric fields.
        let mut stamp: AudioTimeStamp = unsafe { std::mem::zeroed() };
        stamp.mFlags = AudioTimeStampFlags::SampleTimeValid;
        // SAFETY: Called for f32 and f64, with two valid planar channels and the
        // matching input/output descriptions. Only the audio unit borrows them here.
        unsafe {
            for scope in [au::kAudioUnitScope_Input, au::kAudioUnitScope_Output] {
                ensure!(
                    self.set(au::kAudioUnitProperty_StreamFormat, scope, &mono)
                        .is_err(),
                    "rsMeter accepted a mono bus"
                );
                self.set(au::kAudioUnitProperty_StreamFormat, scope, &format)?;
            }
            ok(au::AudioUnitInitialize(self.0), "initialize")?;
            ok(
                au::AudioUnitProcess(
                    self.0,
                    &mut flags,
                    NonNull::from(&mut stamp),
                    N as u32,
                    NonNull::from(&mut list).cast(),
                ),
                "process",
            )?;
            ok(au::AudioUnitUninitialize(self.0), "uninitialize")?;
        }
        Ok(samples)
    }

    fn cocoa_factory(&self, path: &Path) -> Result<&'static AnyClass> {
        // SAFETY: The CocoaUI property transfers one retained URL and class name.
        let (url, name) = unsafe {
            let info: AudioUnitCocoaViewInfo = self.get(au::kAudioUnitProperty_CocoaUI)?;
            (
                CFRetained::from_raw(info.mCocoaAUViewBundleLocation),
                CFRetained::from_raw(info.mCocoaAUViewClass[0]),
            )
        };
        ensure!(
            url.to_file_path()
                .context("invalid bundle URL")?
                .canonicalize()?
                == path
                    .ancestors()
                    .nth(3)
                    .context("missing bundle")?
                    .canonicalize()?
        );
        // Hosts can resolve the class through the advertised NSBundle. A
        // process-wide lookup also finds classes with no bundle, masking a
        // broken editor even when the factory itself works.
        let bundle = NSBundle::bundleWithURL(url.as_ref()).context("invalid Cocoa bundle")?;
        bundle
            .classNamed(name.as_ref())
            .context("Cocoa view factory missing from AU bundle")
    }

    fn view(&self, class: &AnyClass) -> Result<()> {
        let parent = crate::editor_parent()?;
        // SAFETY: The registered class implements AUCocoaUIBase and returns a
        // retained NSObject from new. The unit remains live for every view.
        let factory: Retained<NSObject> = unsafe { msg_send![class, new] };
        let create = |hint: NSSize| {
            // SAFETY: The Cocoa factory accepts this AudioUnit and a by-value NSSize.
            let view: Option<Retained<NSView>> =
                unsafe { msg_send![&*factory, uiViewForAudioUnit: self.0, withSize: hint] };
            view.context("AU did not create a view")
        };
        // SAFETY: ClassInfo transfers one retained property list. A fresh
        // session serializes the editor's default dimensions.
        let state: NonNull<CFType> = unsafe { self.get(au::kAudioUnitProperty_ClassInfo)? };
        // SAFETY: Balance the transferred retain after restoring the state.
        let _saved = unsafe { CFRetained::from_raw(state) };
        // Measuring an unattached view must not change the next opening.
        let probe = create(NSSize::ZERO)?;
        probe.setFrameSize(NSSize::new(1100., 700.));
        drop(probe);
        let wanted = NSSize::new(640., 360.);
        let resized = NSSize::new(480., 315.);
        for (hint, limit) in [(wanted, wanted), (NSSize::ZERO, resized)] {
            let view = create(hint)?;
            let initial = view.frame().size;
            ensure!(
                initial.width > 0.
                    && initial.height > 0.
                    && initial.width <= limit.width
                    && initial.height <= limit.height,
                "unexpected AU editor size {initial:?} for limit {limit:?}"
            );
            view.setFrameSize(wanted);
            parent.parent().addSubview(&view);
            parent.verify(&view)?;
            parent.resize(resized.width, resized.height);
            parent.verify(&view)?;
            view.removeFromSuperview();
            parent.detached()?;
            parent.resize(wanted.width, wanted.height);
        }
        // SAFETY: The retained ClassInfo from this same instance is still live.
        unsafe { self.set(au::kAudioUnitProperty_ClassInfo, 0, &state)? };
        let restored = create(NSSize::ZERO)?.frame().size;
        let hinted = create(NSSize::new(160., 80.))?.frame().size;
        ensure!(
            restored == hinted,
            "host hint replaced saved size {restored:?} with {hinted:?}"
        );
        Ok(())
    }
}

pub(super) fn check(path: &Path, gui: bool) -> Result<()> {
    let unit = Unit::open(path)?;
    let factory = unit.cocoa_factory(path)?;
    if gui {
        unit.view(factory)?;
    }
    // SAFETY: These types correspond to the indicated global SDK properties.
    // ClassInfo transfers one retained property list to the caller.
    unsafe {
        let latency: f64 = unit.get(au::kAudioUnitProperty_Latency)?;
        ensure!(latency == 0.);
        let pointer: NonNull<CFType> = unit.get(au::kAudioUnitProperty_ClassInfo)?;
        let preset = CFRetained::from_raw(pointer);
        unit.set(au::kAudioUnitProperty_ClassInfo, 0, &pointer)?;
        drop(preset);
    }
    for &rate in RATES {
        let double = samples();
        let single = double.map(|c| c.map(|s| s as f32));
        ensure!(
            unit.render(rate, single)?.map(|c| c.map(f32::to_bits))
                == single.map(|c| c.map(f32::to_bits))
        );
        ensure!(
            unit.render(rate, double)?.map(|c| c.map(f64::to_bits))
                == double.map(|c| c.map(f64::to_bits))
        );
    }
    // SAFETY: This trusted, uninitialized meter is idle and passes stereo
    // audio through unchanged. The unit drops immediately after the check.
    unsafe { airwindows_host_kit::check_au_passthrough(unit.0) }?;
    println!(
        "AU passed at {} rates in both precisions and both input callback scopes. Window checks {gui}",
        RATES.len()
    );
    Ok(())
}
