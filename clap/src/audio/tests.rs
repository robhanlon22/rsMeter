//! Drive the real callback with Clack-owned input and output descriptors.
use super::*;
use clack_host::prelude::{
    AudioPortBuffer, AudioPortBufferType, AudioPorts, InputAudioBuffers, InputChannel,
    OutputAudioBuffers,
};

const N: usize = 1882;

fn run(
    processor: &mut Processor,
    source: Option<InputAudioBuffers<'_>>,
    mut destination: OutputAudioBuffers<'_>,
    constant_mask: u64,
    transport: Option<&TransportEvent>,
    events: &InputEvents<'_>,
) {
    assert_eq!(destination.frames_count(), Some(N as u32));
    let outputs = destination.as_raw_buffers();
    // Copy the host's descriptor so we can specify the exact mask. For an
    // in-place process call the two descriptors share their channel data.
    let mut input = match source {
        Some(ref source) => {
            assert_eq!(source.frames_count(), Some(N as u32));
            source.as_raw_buffers()[0]
        }
        None => outputs[0],
    };
    input.constant_mask = constant_mask;
    let inputs = [input];
    #[expect(
        unsafe_code,
        reason = "Borrow Clack test buffers for one process callback"
    )]
    // SAFETY: Clack owns the port descriptors and borrows their channels
    // for this call. The N-frame inputs and outputs are disjoint or identical.
    let audio = unsafe { Audio::from_raw_buffers(&inputs, outputs, N as u32) };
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
    assert_eq!(outputs[0].constant_mask, constant_mask);
}

#[test]
fn hold_preserves_split_buffers_including_special_values() {
    let mut processor = Processor {
        meter: Meter::default(),
    };
    let monitor = processor.meter.monitor();
    monitor.toggle();
    let mut left = [f32::from_bits(0x7fc0_0123); N];
    let mut right = [-0.0_f32; N];
    let mut out = [[1.0_f32; N]; 2];
    let mut inputs = AudioPorts::with_capacity(2, 1);
    let mut outputs = AudioPorts::with_capacity(2, 1);
    let input = inputs.with_input_buffers([AudioPortBuffer {
        latency: 0,
        channels: AudioPortBufferType::f32_input_only([
            InputChannel::constant(&mut left),
            InputChannel::constant(&mut right),
        ]),
    }]);
    let output = outputs.with_output_buffers([AudioPortBuffer {
        latency: 0,
        channels: AudioPortBufferType::f32_output_only(out.each_mut().map(|c| &mut c[..])),
    }]);
    run(
        &mut processor,
        Some(input),
        output,
        3,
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
    };
    let mut data = [[0.25_f64; N]; 2];
    data[1][0] = 1.;
    let mut outputs = AudioPorts::with_capacity(2, 1);
    let output = outputs.with_output_buffers([AudioPortBuffer {
        latency: 0,
        channels: AudioPortBufferType::f64_output_only(data.each_mut().map(|c| &mut c[..])),
    }]);
    let stopped = TransportEvent {
        header: EventHeader::new_core(0, clack_plugin::events::EventFlags::empty()),
        flags: TransportFlags::HAS_SECONDS_TIMELINE,
        song_pos_seconds: 1.0.into(),
        song_pos_beats: 0.0.into(),
        tempo: 0.0,
        tempo_inc: 0.0,
        loop_start_beats: 0.0.into(),
        loop_end_beats: 0.0.into(),
        loop_start_seconds: 0.0.into(),
        loop_end_seconds: 0.0.into(),
        bar_start: 0.0.into(),
        bar_number: 0,
        time_signature_numerator: 4,
        time_signature_denominator: 4,
    };
    let start = TransportEvent {
        header: EventHeader::new_core(1, clack_plugin::events::EventFlags::empty()),
        flags: TransportFlags::IS_PLAYING,
        ..stopped
    };
    run(
        &mut processor,
        None,
        output,
        1,
        Some(&stopped),
        &InputEvents::from_buffer(&[start]),
    );
    assert_eq!(data[1][0], 1.);
    let mut reader = processor.meter.monitor().reader();
    reader.drain(|_| panic!("stopped sample should not count"));
    processor.meter.process(Transport::Playing, [[0.0; 2]]);
    let mut frames = Vec::new();
    reader.drain(|frame| frames.push(frame.unwrap()));
    assert_eq!(frames.len(), 1);
    let mut reference = rs_meter::Analyzer::new(44100., Precision::Double).unwrap();
    for _ in 1..N {
        reference.push([0.25; 2]);
    }
    assert_eq!(Some(frames[0]), reference.push([0.; 2]));
}
