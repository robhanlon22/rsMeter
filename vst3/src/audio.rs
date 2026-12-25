//! Stereo pass-through. All host pointers are scoped to a single process call.
use crate::component::{Component, bus};
use rs_meter::{Meter, Precision, Transport};
use std::ptr;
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

impl IProcessContextRequirementsTrait for Component {
    unsafe fn getProcessContextRequirements(&self) -> u32 {
        kNeedTransportState as uint32
    }
}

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
        // SAFETY: The host supplies arrays of stereo buses in the validated format.
        // Inactive buses are never read. Neither the bus nor its pointers escape.
        unsafe {
            let input = engine.input.then(|| data.inputs.read());
            let output = engine.output.then(|| data.outputs.read());
            if input.is_some_and(|b| b.numChannels != 2)
                || output.is_some_and(|b| b.numChannels != 2)
            {
                return kInvalidArgument;
            }
            let frames = data.numSamples as usize;
            let silence = input.map_or(3, |b| b.silenceFlags & 3);
            let result = match engine.precision {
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
            };
            if result == kResultOk && output.is_some() {
                (*data.outputs).silenceFlags = silence;
            }
            result
        }
    }
}

/// Caller has checked channel counts and process precision. Each active bus
/// supplies two pointers valid for `frames` samples, possibly exactly in place.
unsafe fn transfer<T: Copy + Default + Into<f64>>(
    meter: &mut Meter,
    transport: Transport,
    frames: usize,
    input: Option<*mut *mut T>,
    output: Option<*mut *mut T>,
) -> tresult {
    if input.is_some_and(|p| p.is_null()) || output.is_some_and(|p| p.is_null()) {
        return kInvalidArgument;
    }
    // SAFETY: A checked stereo bus points to two initialized channel pointers.
    let channels = |bus: *mut *mut T| unsafe { [bus.read(), bus.add(1).read()] };
    let src = input.map(channels);
    let dst = output.map(channels);
    if src
        .iter()
        .chain(&dst)
        .flatten()
        .any(|p| p.is_null() || !p.is_aligned())
    {
        return kInvalidArgument;
    }
    if let Some([left, right]) = src {
        // SAFETY: The host guarantees both input channels contain frames samples.
        // The iterator finishes before any output is written, including in-place.
        meter.process(
            transport,
            (0..frames).map(|i| unsafe { [left.add(i).read(), right.add(i).read()] }),
        );
    } else {
        meter.process(transport, std::iter::repeat_n([T::default(); 2], frames));
    }
    if let Some(dest) = dst {
        if let Some([left, right]) = src
            && dest[0] == right
            && dest[0] != left
        {
            // Left output reuses right input. Read the stereo pair before
            // writing either channel, including when both planes are swapped.
            for i in 0..frames {
                // SAFETY: All four planes span the block. Cross-channel reuse
                // aliases whole planes, so writes cannot affect later frames.
                unsafe {
                    let pair = [left.add(i).read(), right.add(i).read()];
                    dest[0].add(i).write(pair[0]);
                    dest[1].add(i).write(pair[1]);
                }
            }
            return kResultOk;
        }
        for (ch, out) in dest.into_iter().enumerate() {
            // SAFETY: The destination is writable for frames samples. Copy allows
            // overlap. All-bits-zero is silence for the two supported float types.
            unsafe {
                match src {
                    Some(input) if input[ch] != out => ptr::copy(input[ch], out, frames),
                    Some(_) => {}
                    None => ptr::write_bytes(out, 0, frames),
                }
            }
        }
    }
    kResultOk
}

#[cfg(test)]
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
