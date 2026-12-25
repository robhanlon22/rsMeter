//! Transparent stereo transfer with transport changes at CLAP event offsets.
use super::Main;
use clack_plugin::{
    events::event_types::{TransportEvent, TransportFlags},
    prelude::*,
    process::audio::PairedChannels,
};
use rs_meter::{Meter, Precision, Transport};

const INVALID: PluginError =
    PluginError::Message("expected stereo ports with matching sample sizes");

pub(super) struct Processor {
    meter: Meter,
    precision: Precision,
}

impl<'a> PluginAudioProcessor<'a, (), Main<'a>> for Processor {
    fn activate(
        _: HostAudioProcessorHandle<'a>,
        main: &Main<'a>,
        _: &'a (),
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let mut meter = main
            .meter
            .take()
            .ok_or(PluginError::Message("already active"))?;
        let precision = Precision::Single;
        if meter.prepare(config.sample_rate, precision).is_err() {
            main.meter.set(Some(meter));
            return Err(PluginError::Message("unsupported sample rate"));
        }
        Ok(Self { meter, precision })
    }

    fn deactivate(self, main: &Main<'a>) {
        main.meter.set(Some(self.meter));
    }

    fn reset(&mut self) {
        self.meter.reset();
    }

    fn process(
        &mut self,
        process: Process<'_>,
        mut audio: Audio<'_>,
        events: Events<'_>,
    ) -> Result<ProcessStatus, PluginError> {
        if audio.frames_count() == 0 {
            return Ok(ProcessStatus::Continue);
        }
        if audio.input_port_count() != 1 || audio.output_port_count() != 1 {
            return Err(INVALID);
        }
        let mut ports = audio.port_pair(0).ok_or(INVALID)?;
        let (mask, _) = ports.constant_masks();
        ports.output().ok_or(INVALID)?.set_constant_mask(mask);
        let state = process.transport.map_or(Transport::Free, transport);
        match ports.channels().map_err(|_| INVALID)? {
            SampleType::F32(pair) => self.transfer(pair, Precision::Single, state, events.input)?,
            SampleType::F64(pair) => self.transfer(pair, Precision::Double, state, events.input)?,
            SampleType::Both(..) => return Err(INVALID),
        }
        Ok(ProcessStatus::Continue)
    }
}

impl Processor {
    fn transfer<T: Copy + Into<f64>>(
        &mut self,
        mut channels: PairedChannels<'_, T>,
        precision: Precision,
        mut state: Transport,
        events: &InputEvents<'_>,
    ) -> Result<(), PluginError> {
        if channels.input_channel_count() != 2 || channels.output_channel_count() != 2 {
            return Err(INVALID);
        }
        if precision != self.precision {
            self.meter.set_precision(precision);
            self.precision = precision;
        }
        // Always copy split buffers, including during Hold. In-place needs no write.
        let left = pass(channels.channel_pair(0).ok_or(INVALID)?)?;
        let right = pass(channels.channel_pair(1).ok_or(INVALID)?)?;
        let pairs = |range: std::ops::Range<usize>| range.map(|i| [left[i], right[i]]);
        let mut start = 0;
        for event in events.iter().filter_map(|e| e.as_event::<TransportEvent>()) {
            let offset = (event.header().time() as usize).clamp(start, left.len());
            self.meter.process(state, pairs(start..offset));
            state = transport(event);
            start = offset;
        }
        self.meter.process(state, pairs(start..left.len()));
        Ok(())
    }
}

fn pass<T: Copy>(pair: ChannelPair<'_, T>) -> Result<&[T], PluginError> {
    match pair {
        ChannelPair::InPlace(data) => Ok(data),
        ChannelPair::InputOutput(input, output) => {
            output.copy_from_slice(input);
            Ok(output)
        }
        _ => Err(INVALID),
    }
}

fn transport(event: &TransportEvent) -> Transport {
    if event.flags.contains(TransportFlags::IS_PLAYING) {
        Transport::Playing
    } else if (event.flags.contains(TransportFlags::HAS_SECONDS_TIMELINE)
        && event.song_pos_seconds.to_float() > 0.)
        || (event.flags.contains(TransportFlags::HAS_BEATS_TIMELINE)
            && event.song_pos_beats.to_float() > 0.)
    {
        Transport::Stopped
    } else {
        Transport::Free
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap_sys::audio_buffer::clap_audio_buffer;
    use std::ptr::null_mut;

    const N: usize = 1882;

    fn run(
        processor: &mut Processor,
        input: clap_audio_buffer,
        output: &mut clap_audio_buffer,
        transport: Option<&TransportEvent>,
        events: &InputEvents<'_>,
    ) {
        let inputs = [input];
        // SAFETY: Both cases below keep both stereo buffers valid for N frames
        // throughout the call. In-place channels use identical input/output pointers.
        let audio =
            unsafe { Audio::from_raw_buffers(&inputs, std::slice::from_mut(output), N as u32) };
        let process = Process {
            transport,
            steady_time: Some(0),
        };
        let mut sink = OutputEvents::void();
        let events = Events {
            input: events,
            output: &mut sink,
        };
        let counts = allocation_counter::measure(|| {
            processor.process(process, audio, events).unwrap();
        });
        assert_eq!(counts.count_total, 0);
        assert_eq!(output.constant_mask, input.constant_mask);
    }

    #[test]
    fn hold_preserves_split_buffers_including_special_values() {
        let mut processor = Processor {
            meter: Meter::default(),
            precision: Precision::Single,
        };
        let monitor = processor.meter.monitor();
        monitor.toggle();
        let mut left = [f32::from_bits(0x7fc0_0123); N];
        let mut right = [-0.0_f32; N];
        let mut out = [[1.0_f32; N]; 2];
        let mut a = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut b = out.each_mut().map(|c| c.as_mut_ptr());
        let input = clap_audio_buffer {
            data32: a.as_mut_ptr(),
            data64: null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 3,
        };
        let mut output = clap_audio_buffer {
            data32: b.as_mut_ptr(),
            constant_mask: 0,
            ..input
        };
        run(
            &mut processor,
            input,
            &mut output,
            None,
            &InputEvents::empty(),
        );
        assert_eq!(out[0].map(f32::to_bits), left.map(f32::to_bits));
        assert_eq!(out[1].map(f32::to_bits), right.map(f32::to_bits));
        monitor
            .reader()
            .drain(|_| panic!("meter advanced while held"));
    }

    #[test]
    fn in_place_double_process_obeys_a_mid_block_start() {
        let mut processor = Processor {
            meter: Meter::default(),
            precision: Precision::Single,
        };
        let mut data = [[0.25_f64; N]; 2];
        data[1][0] = 1.;
        let mut buffers = data.each_mut().map(|c| c.as_mut_ptr());
        let input = clap_audio_buffer {
            data32: null_mut(),
            data64: buffers.as_mut_ptr(),
            channel_count: 2,
            latency: 0,
            constant_mask: 1,
        };
        let mut output = clap_audio_buffer {
            constant_mask: 0,
            ..input
        };
        // SAFETY: All-zero numeric fields and flags are valid. Fill the typed
        // header before offering this event to the CLAP event list.
        let mut stopped: TransportEvent = unsafe { std::mem::zeroed() };
        stopped.header = EventHeader::new_core(0, clack_plugin::events::EventFlags::empty());
        stopped.flags = TransportFlags::HAS_SECONDS_TIMELINE;
        stopped.song_pos_seconds = 1.0.into();
        let start = TransportEvent {
            header: EventHeader::new_core(1, clack_plugin::events::EventFlags::empty()),
            flags: TransportFlags::IS_PLAYING,
            ..stopped
        };
        run(
            &mut processor,
            input,
            &mut output,
            Some(&stopped),
            &InputEvents::from_buffer(&[start]),
        );
        assert_eq!(processor.precision, Precision::Double);
        assert_eq!(data[1][0], 1.);
        let mut reader = processor.meter.monitor().reader();
        reader.drain(|_| panic!("stopped sample should not count"));
        processor.meter.process(Transport::Playing, [[0.0; 2]]);
        let mut frames = Vec::new();
        reader.drain(|frame| frames.push(frame.unwrap()));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0][1].peak, 0.5);
    }
}
