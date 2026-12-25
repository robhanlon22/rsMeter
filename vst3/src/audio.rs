//! Stereo pass-through. All host pointers are scoped to a single process call.
mod planes;

use crate::component::{Component, bus};
use planes::transfer;
use rs_meter::{Meter, Precision, Transport};
use vst3::Steinberg::{
    TBool,
    Vst::{
        BusDirection, IAudioProcessorTrait,
        IProcessContextRequirements_::Flags_::kNeedTransportState,
        IProcessContextRequirementsTrait, MediaTypes_,
        ProcessContext_::StatesAndFlags_::kPlaying,
        ProcessData, ProcessSetup, SpeakerArr, SpeakerArrangement,
        SymbolicSampleSizes_::{kSample32, kSample64},
        kNoTail,
    },
    kInvalidArgument, kResultFalse, kResultOk, tresult,
};
use vst3::Steinberg::{int32, uint32};

pub(super) struct Engine {
    meter: Meter,
    pub(super) input: bool,
    pub(super) output: bool,
    pub(super) active: bool,
    max_block: i32,
    precision: Precision,
}

#[forbid(unsafe_code)]
impl Engine {
    pub(super) fn new(meter: Meter) -> Self {
        Self {
            meter,
            input: true,
            output: true,
            active: false,
            max_block: 0,
            precision: Precision::Single,
        }
    }
}

fn precision(code: i32) -> Option<Precision> {
    if code == kSample32 as int32 {
        Some(Precision::Single)
    } else if code == kSample64 as int32 {
        Some(Precision::Double)
    } else {
        None
    }
}

#[expect(unsafe_code, reason = "VST3 requires an unsafe transport query")]
impl IProcessContextRequirementsTrait for Component {
    unsafe fn getProcessContextRequirements(&self) -> u32 {
        kNeedTransportState as uint32
    }
}

#[expect(
    unsafe_code,
    reason = "VST3 process callbacks borrow buses and channel pointers"
)]
impl IAudioProcessorTrait for Component {
    unsafe fn setBusArrangements(
        &self,
        inputs: *mut SpeakerArrangement,
        n_in: i32,
        outputs: *mut SpeakerArrangement,
        n_out: i32,
    ) -> tresult {
        if n_in != 1 || n_out != 1 || inputs.is_null() || outputs.is_null() {
            return kResultFalse;
        }
        // SAFETY: Both initialized arrays have exactly one element.
        if unsafe { *inputs == SpeakerArr::kStereo && *outputs == SpeakerArr::kStereo } {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn getBusArrangement(
        &self,
        direction: BusDirection,
        index: i32,
        output: *mut SpeakerArrangement,
    ) -> tresult {
        if !bus(MediaTypes_::kAudio as int32, direction, index) || output.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: The caller supplies one writable speaker arrangement.
        unsafe { output.write(SpeakerArr::kStereo) };
        kResultOk
    }

    unsafe fn canProcessSampleSize(&self, size: i32) -> tresult {
        if precision(size).is_some() {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn getLatencySamples(&self) -> u32 {
        0
    }
    unsafe fn getTailSamples(&self) -> u32 {
        kNoTail
    }

    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult {
        // SAFETY: The non-null pointer is valid for the duration of setup.
        let Some(setup) = (unsafe { setup.as_ref() }) else {
            return kInvalidArgument;
        };
        let Some(precision) = precision(setup.symbolicSampleSize) else {
            return kResultFalse;
        };
        let Ok(mut engine) = self.audio.try_borrow_mut() else {
            return kResultFalse;
        };
        if setup.maxSamplesPerBlock <= 0
            || engine.meter.prepare(setup.sampleRate, precision).is_err()
        {
            return kResultFalse;
        }
        engine.max_block = setup.maxSamplesPerBlock;
        engine.precision = precision;
        kResultOk
    }

    unsafe fn setProcessing(&self, _: TBool) -> tresult {
        // Preserve the current sweep when a DAW suspends between blocks.
        kResultOk
    }

    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        // SAFETY: VST3 supplies one initialized ProcessData for this callback.
        let Some(data) = (unsafe { data.as_ref() }) else {
            return kInvalidArgument;
        };
        if data.numSamples == 0 || (data.numInputs == 0 && data.numOutputs == 0) {
            return kResultOk;
        }
        let Ok(mut engine) = self.audio.try_borrow_mut() else {
            return kResultFalse;
        };
        if !engine.active
            || !(1..=engine.max_block).contains(&data.numSamples)
            || Some(engine.precision) != precision(data.symbolicSampleSize)
        {
            return kResultFalse;
        }
        if !(0..=1).contains(&data.numInputs)
            || !(0..=1).contains(&data.numOutputs)
            || (engine.input && (data.numInputs != 1 || data.inputs.is_null()))
            || (engine.output && (data.numOutputs != 1 || data.outputs.is_null()))
        {
            return kInvalidArgument;
        }
        // SAFETY: ProcessContext is nullable, borrowed, and provides state and projectTimeSamples.
        let transport = match unsafe { data.processContext.as_ref() } {
            Some(context) if context.state & kPlaying as uint32 != 0 => Transport::Playing,
            Some(context) if context.projectTimeSamples > 0 => Transport::Stopped,
            _ => Transport::Free,
        };
        // SAFETY: The preceding checks prove that each active bus has a
        // non-null descriptor. Read copies so a shared descriptor is legal.
        let (input, output) = unsafe {
            (
                engine.input.then(|| data.inputs.read()),
                engine.output.then(|| data.outputs.read()),
            )
        };
        if input.is_some_and(|b| b.numChannels != 2) || output.is_some_and(|b| b.numChannels != 2) {
            return kInvalidArgument;
        }
        let frames = data.numSamples as usize;
        let silence = input.map_or(3, |b| b.silenceFlags & 3);
        // SAFETY: The negotiated sample size selects the active union fields.
        // VST3 lends each stereo bus for this block only.
        let result = unsafe {
            match engine.precision {
                Precision::Single => transfer(
                    &mut engine.meter,
                    transport,
                    frames,
                    input.map(|b| b.__field0.channelBuffers32),
                    output.map(|b| b.__field0.channelBuffers32),
                ),
                Precision::Double => transfer(
                    &mut engine.meter,
                    transport,
                    frames,
                    input.map(|b| b.__field0.channelBuffers64),
                    output.map(|b| b.__field0.channelBuffers64),
                ),
            }
        };
        if result == kResultOk && output.is_some() {
            // SAFETY: The active output descriptor remains writable until return.
            unsafe { (*data.outputs).silenceFlags = silence };
        }
        result
    }
}

#[cfg(test)]
#[expect(
    unsafe_code,
    reason = "Drive the VST3 callbacks with host-owned storage"
)]
mod tests {
    use super::*;
    use vst3::Steinberg::Vst::{
        AudioBusBuffers, AudioBusBuffers__type0, IComponentTrait, ProcessContext,
    };

    const N: usize = 1882;

    fn component(size: i32) -> Component {
        let c = Component::new();
        let mut setup = ProcessSetup {
            processMode: 0,
            symbolicSampleSize: size,
            sampleRate: 44100.,
            maxSamplesPerBlock: N as i32,
        };
        // SAFETY: All pointers refer to initialized local data.
        unsafe {
            assert_eq!(c.setupProcessing(&mut setup), kResultOk);
            assert_eq!(c.setActive(1), kResultOk);
            assert_eq!(c.setProcessing(1), kResultOk);
        }
        c
    }

    #[test]
    fn split_float_preserves_bits_and_silence_while_stopped() {
        let c = component(kSample32 as int32);
        let mut left = [f32::from_bits(0xffc0_0134); N];
        let mut right = [-0.0_f32; N];
        let mut input = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut results = [[0_f32; N]; 2];
        let mut output = results.each_mut().map(|x| x.as_mut_ptr());
        let mut src = AudioBusBuffers {
            numChannels: 2,
            silenceFlags: 2,
            __field0: AudioBusBuffers__type0 {
                channelBuffers32: input.as_mut_ptr(),
            },
        };
        let mut dst = AudioBusBuffers {
            numChannels: 2,
            silenceFlags: 0,
            __field0: AudioBusBuffers__type0 {
                channelBuffers32: output.as_mut_ptr(),
            },
        };
        // SAFETY: These C records contain only numbers and nullable pointers.
        let (mut data, mut ctx): (ProcessData, ProcessContext) = unsafe { std::mem::zeroed() };
        ctx.projectTimeSamples = 123;
        data.processContext = &mut ctx;
        data.numSamples = N as i32;
        data.numInputs = 1;
        data.numOutputs = 1;
        data.inputs = &mut src;
        data.outputs = &mut dst;
        let counts = allocation_counter::measure(|| {
            // SAFETY: Both local stereo buffers are valid for N f32 samples per channel.
            assert_eq!(unsafe { c.process(&mut data) }, kResultOk);
        });
        assert_eq!(counts.count_total, 0);
        assert!(c.audio.borrow().meter.monitor().paused());
        assert_eq!(dst.silenceFlags, 2);
        assert_eq!(results[0].map(f32::to_bits), left.map(f32::to_bits));
        assert_eq!(results[1].map(f32::to_bits), right.map(f32::to_bits));
    }

    #[test]
    fn cross_routed_output_does_not_overwrite_the_other_input() {
        let mut meter = Meter::default();
        let mut left = [0.125_f32, -0., 0.5];
        let mut right = [-1_f32, 0.25, -0.125];
        let expected = [left, right].map(|c| c.map(f32::to_bits));
        let mut input = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut output = [input[1], input[0]];
        // SAFETY: Both planes are live for three floats. The caller reuses
        // them in reverse output order, as with a stereo channel permutation.
        let result = unsafe {
            transfer(
                &mut meter,
                Transport::Free,
                3,
                Some(input.as_mut_ptr()),
                Some(output.as_mut_ptr()),
            )
        };
        assert_eq!(result, kResultOk);
        assert_eq!([right, left].map(|c| c.map(f32::to_bits)), expected);
    }

    #[test]
    fn double_in_place_uses_both_channels_and_validates_sizes() {
        let c = component(kSample64 as int32);
        let mut samples = [[0.25_f64; N], [-0.0625; N]];
        let mut channels = samples.each_mut().map(|x| x.as_mut_ptr());
        let mut bus = AudioBusBuffers {
            numChannels: 2,
            silenceFlags: 0,
            __field0: AudioBusBuffers__type0 {
                channelBuffers64: channels.as_mut_ptr(),
            },
        };
        // SAFETY: This C record contains only numbers and nullable pointers.
        let mut data: ProcessData = unsafe { std::mem::zeroed() };
        data.symbolicSampleSize = kSample64 as int32;
        data.numInputs = 1;
        data.numOutputs = 1;
        data.inputs = &raw mut bus;
        data.outputs = &raw mut bus;
        // SAFETY: Both buses alias the same initialized storage. Invalid sizes are
        // rejected before the driver would read the channel pointers.
        unsafe {
            assert_eq!(c.process(&mut data), kResultOk);
            data.numSamples = N as i32 + 1;
            assert_ne!(c.process(&mut data), kResultOk);
            data.numSamples -= 1;
            let counts = allocation_counter::measure(|| {
                assert_eq!(c.process(&mut data), kResultOk);
            });
            assert_eq!(counts.count_total, 0);
        }
        assert_eq!(samples[0], [0.25; N]);
        assert_eq!(samples[1], [-0.0625; N]);
        let mut frames = Vec::new();
        c.audio
            .borrow()
            .meter
            .monitor()
            .reader()
            .drain(|f| frames.push(f.unwrap()));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0][0].peak, 0.5);
        assert_eq!(frames[0][1].peak, 0.25);
    }
}
