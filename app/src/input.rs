//! Input-only standalone transports. No stream connects the microphone to speakers.
use anyhow::{Context, Result, bail, ensure};
use cpal::{
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use hound::WavReader;
use rs_meter::{Analyzer, Meter, Monitor, Precision, Transport};
use std::{
    io::Read,
    path::Path,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

/// Keeping the input alive owns either the device stream or a cancellation sender.
/// Dropping the latter wakes a waiting file worker immediately, even on hold.
enum Source {
    Live { _stream: Stream },
    File { _stop: Sender<()> },
}

pub(super) struct Input {
    _source: Source,
    pub(super) name: String,
    pub(super) monitor: Monitor,
    pub(super) finished: Receiver<Result<()>>,
}

impl Input {
    pub(super) fn live() -> Result<Self> {
        let device = cpal::default_host()
            .default_input_device()
            .context("No default input device")?;
        let name = device.description()?.name().to_owned();
        let supported = device.default_input_config()?;
        let format = supported.sample_format();
        let config = supported.config();
        ensure!(config.channels != 0, "The device has no input channels");
        let mut meter = Meter::default();
        let precision = if format == SampleFormat::F64 {
            Precision::Double
        } else {
            Precision::Single
        };
        meter.prepare(config.sample_rate.into(), precision)?;
        let monitor = meter.monitor();
        let (report, finished) = mpsc::sync_channel(1);
        let on_error = move |error: cpal::Error| {
            if !matches!(
                error.kind(),
                cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
            ) {
                let _ = report.try_send(Err(error.into()));
            }
        };
        let build = match format {
            SampleFormat::F32 => stream::<f32>,
            SampleFormat::F64 => stream::<f64>,
            SampleFormat::I8 => stream::<i8>,
            SampleFormat::I16 => stream::<i16>,
            SampleFormat::I24 => stream::<cpal::I24>,
            SampleFormat::I32 => stream::<i32>,
            SampleFormat::I64 => stream::<i64>,
            SampleFormat::U8 => stream::<u8>,
            SampleFormat::U16 => stream::<u16>,
            SampleFormat::U24 => stream::<cpal::U24>,
            SampleFormat::U32 => stream::<u32>,
            SampleFormat::U64 => stream::<u64>,
            _ => bail!("Unsupported input format {format}"),
        };
        let stream = build(&device, config, meter, Box::new(on_error))?;
        stream.play()?;
        Ok(Self {
            _source: Source::Live { _stream: stream },
            name,
            monitor,
            finished,
        })
    }

    pub(super) fn file(path: &Path) -> Result<Self> {
        let wav = WavReader::open(path).context("Cannot open WAV")?;
        let spec = wav.spec();
        ensure!(spec.channels > 0 && wav.duration() > 0, "Empty WAV");
        let mut meter = Meter::default();
        meter.prepare(spec.sample_rate.into(), Precision::Single)?;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let monitor = meter.monitor();
        let (stop, cancel) = mpsc::channel();
        let (report, finished) = mpsc::channel();
        thread::Builder::new()
            .name("WAV reader".into())
            .spawn(move || {
                let _ = report.send(read_wav(wav, &mut meter, &cancel));
            })?;
        Ok(Self {
            _source: Source::File { _stop: stop },
            name,
            monitor,
            finished,
        })
    }
}

fn stream<T>(
    device: &Device,
    config: StreamConfig,
    mut meter: Meter,
    on_error: Box<dyn FnMut(cpal::Error) + Send>,
) -> Result<Stream>
where
    T: SizedSample,
    f64: FromSample<T>,
{
    let channels = usize::from(config.channels);
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _| {
            let pairs = data.chunks_exact(channels).map(|chunk| {
                let l = chunk[0].to_sample::<f64>();
                [l, chunk.get(1).map_or(l, |r| r.to_sample::<f64>())]
            });
            meter.process(Transport::Free, pairs);
        },
        on_error,
        None,
    )?)
}

fn read_wav<R: Read>(wav: WavReader<R>, meter: &mut Meter, cancel: &Receiver<()>) -> Result<()> {
    let spec = wav.spec();
    let rate = f64::from(spec.sample_rate);
    let window = Analyzer::new(rate, Precision::Single)?.window_samples();
    let frames = wav.duration();
    let padded_len = u64::from(frames).next_multiple_of(u64::from(window));
    let mut position = 0;
    let mut next = Instant::now();
    let interval = Duration::from_secs_f64(f64::from(window) / rate);
    // Type erase the decoder only on this file thread. Files advance at their actual
    // rate, one measured window per tick, and stop advancing while the display is held.
    let mut samples: Box<dyn Iterator<Item = hound::Result<f32>> + '_> = match spec.sample_format {
        hound::SampleFormat::Float => Box::new(wav.into_samples::<f32>()),
        hound::SampleFormat::Int => {
            ensure!(
                (1..=32).contains(&spec.bits_per_sample),
                "Unsupported PCM width"
            );
            let scale = 2.0_f32.powi(1 - i32::from(spec.bits_per_sample));
            Box::new(
                wav.into_samples::<i32>()
                    .map(move |result| result.map(|v| v as f32 * scale)),
            )
        }
    };
    while position < padded_len {
        match cancel.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let mut error = None;
        let block = std::iter::from_fn(|| {
            if position >= u64::from(frames) {
                position += 1;
                return Some([0.; 2]);
            }
            let mut pair = [0.; 2];
            for channel in 0..spec.channels {
                let sample = match samples
                    .next()
                    .unwrap_or(Err(hound::Error::FormatError("Truncated WAV")))
                {
                    Ok(value) => value,
                    Err(e) => {
                        error = Some(e);
                        return None;
                    }
                };
                if channel < 2 {
                    pair[usize::from(channel)] = sample;
                }
            }
            if spec.channels == 1 {
                pair[1] = pair[0];
            }
            position += 1;
            Some(pair)
        })
        .take(window as usize);
        meter.process(Transport::Free, block);
        if let Some(err) = error {
            return Err(err.into());
        }
        next = (next + interval).max(Instant::now());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{WavSpec, WavWriter};
    use std::io::Cursor;

    fn fixture(channels: u16, bits: u16, float: bool) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        let spec = WavSpec {
            sample_rate: 44100,
            channels,
            bits_per_sample: bits,
            sample_format: if float {
                hound::SampleFormat::Float
            } else {
                hound::SampleFormat::Int
            },
        };
        let mut writer = WavWriter::new(&mut data, spec).unwrap();
        for v in [0.25, -0.0625, 0.5, -0.5].iter().take(channels.into()) {
            if float {
                writer.write_sample(*v).unwrap();
            } else {
                writer
                    .write_sample((*v * 2_f32.powi(i32::from(bits) - 1)) as i32)
                    .unwrap();
            }
        }
        writer.finalize().unwrap();
        data.into_inner()
    }

    #[test]
    fn reads_mono_stereo_and_first_pair_and_pads_short_files_once() {
        for (bits, float) in [
            (8, false),
            (16, false),
            (24, false),
            (32, false),
            (32, true),
        ] {
            for channels in [1, 2, 4] {
                let mut meter = Meter::default();
                let (_stop, cancel) = mpsc::channel();
                let data = fixture(channels, bits, float);
                let wav = WavReader::new(data.as_slice()).unwrap();
                read_wav(wav, &mut meter, &cancel).unwrap();
                let mut frames = Vec::new();
                meter
                    .monitor()
                    .reader()
                    .drain(|frame| frames.push(frame.unwrap()));
                assert_eq!(frames.len(), 1);
                assert_eq!(frames[0][0].peak, 0.5);
                assert_eq!(frames[0][1].peak, if channels == 1 { 0.5 } else { 0.25 });
            }
        }
    }

    #[test]
    fn truncated_file_reports_an_error_and_cancel_breaks_hold() {
        let mut data = fixture(2, 16, false);
        data.pop();
        let mut meter = Meter::default();
        let (stop, cancel) = mpsc::channel();
        let wav = || WavReader::new(data.as_slice()).unwrap();
        assert!(read_wav(wav(), &mut meter, &cancel).is_err());
        meter.monitor().toggle();
        drop(stop);
        assert!(read_wav(wav(), &mut meter, &cancel).is_ok());
    }
}
