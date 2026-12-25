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
        if meter
            .prepare(config.sample_rate, Precision::Single)
            .is_err()
        {
            main.meter.set(Some(meter));
            return Err(PluginError::Message("unsupported sample rate"));
        }
        Ok(Self { meter })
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
        // Always copy split buffers, including during Hold. In-place needs no write.
        let left = pass(channels.channel_pair(0).ok_or(INVALID)?)?;
        let right = pass(channels.channel_pair(1).ok_or(INVALID)?)?;
        self.meter.set_precision(precision);
        let mut start = 0;
        for event in events.iter().filter_map(|e| e.as_event::<TransportEvent>()) {
            let offset = (event.header().time() as usize).clamp(start, left.len());
            self.meter
                .process_planar(state, [&left[start..offset], &right[start..offset]]);
            state = transport(event);
            start = offset;
        }
        self.meter
            .process_planar(state, [&left[start..], &right[start..]]);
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
mod tests;
