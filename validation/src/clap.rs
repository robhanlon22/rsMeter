//! CLAP descriptor, extensions, state streams, pass-through, and editor lifecycle.
use crate::{BUILD, N, NAME, RATES, VENDOR, samples};
use anyhow::{Context, Result, ensure};
use clack_extensions::{
    audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts},
    gui::{AspectRatioStrategy, GuiConfiguration, GuiSize, PluginGui},
    latency::PluginLatency,
    state::PluginState,
};
use clack_host::prelude::*;
use std::path::Path;

struct Host;
impl HostHandlers for Host {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

pub(super) fn check(path: &Path, gui: bool) -> Result<()> {
    // SAFETY: Load only this workspace's locally built CLAP binary. Clack
    // retains the library until the last plug-in instance is destroyed.
    let entry = unsafe { PluginEntry::load(path) }?;
    #[cfg(windows)]
    airwindows_host_kit::verify_mapping(path, true)?;
    let factory = entry.get_plugin_factory().context("missing CLAP factory")?;
    let mut descriptors = factory.plugin_descriptors();
    let plugin = descriptors.next().context("missing CLAP descriptor")?;
    ensure!(descriptors.next().is_none());
    let id = plugin.id().context("no ID")?;
    ensure!(id == c"rsAirwindows.Meter" && plugin.name().context("no name")?.to_str()? == NAME);
    ensure!(plugin.vendor().context("no vendor")?.to_str()? == VENDOR);
    ensure!(plugin.version().context("no version")?.to_str()? == BUILD);
    let info = HostInfo::new(
        "rsMeter verification",
        VENDOR,
        env!("CARGO_PKG_REPOSITORY"),
        BUILD,
    )?;
    let mut instance = PluginInstance::<Host>::new(|()| (), |_| (), &entry, id, &info)?;
    {
        let handle = instance.plugin_handle();
        let ports = handle
            .get_extension::<PluginAudioPorts>()
            .context("missing audio ports")?;
        let mut buffer = AudioPortInfoBuffer::new();
        for input in [true, false] {
            ensure!(ports.count(&handle, input) == 1);
            let port = ports
                .get(&handle, 0, input, &mut buffer)
                .context("missing port")?;
            ensure!(port.channel_count == 2 && port.port_type == Some(AudioPortType::STEREO));
            ensure!(port.in_place_pair == Some(ClapId::new(0)));
            ensure!(
                port.flags
                    .contains(AudioPortFlags::IS_MAIN | AudioPortFlags::SUPPORTS_64BITS)
            );
        }
        let state = handle
            .get_extension::<PluginState>()
            .context("missing state")?;
        let editor = handle.get_extension::<PluginGui>().context("missing GUI")?;
        let api = editor.get_preferred_api(&handle).context("no window API")?;
        ensure!(editor.is_api_supported(&handle, api) && !api.is_floating);
        ensure!(!editor.is_api_supported(
            &handle,
            GuiConfiguration {
                is_floating: true,
                ..api
            }
        ));
        ensure!(editor.get_size(&handle).is_none());
        editor.create(&handle, api)?;
        let hints = editor
            .get_resize_hints(&handle)
            .context("no resize hints")?;
        ensure!(
            hints.can_resize_horizontally
                && hints.can_resize_vertically
                && matches!(hints.strategy, AspectRatioStrategy::Disregard)
        );
        let portrait = GuiSize {
            width: 320,
            height: 480,
        };
        ensure!(editor.adjust_size(&handle, portrait) == Some(portrait));
        let small = GuiSize {
            width: 640,
            height: 360,
        };
        ensure!(editor.can_resize(&handle) && editor.adjust_size(&handle, small) == Some(small));
        editor.set_size(&handle, small)?;
        let mut bytes = Vec::new();
        state.save(&handle, &mut bytes)?;
        ensure!(bytes.len() == 12);
        editor.set_size(
            &handle,
            GuiSize {
                width: 160,
                height: 80,
            },
        )?;
        state.load(&handle, &mut bytes.as_slice())?;
        ensure!(editor.get_size(&handle) == Some(small));
        editor.destroy(&handle);
        ensure!(editor.get_size(&handle).is_none());
        editor.create(&handle, api)?;
        ensure!(editor.get_size(&handle) == Some(small));
        editor.destroy(&handle);
    }
    for &rate in RATES {
        process(&mut instance, rate)?;
    }
    if gui {
        let mut window = crate::editor_parent()?;
        for rate in [44100., 192000.] {
            let handle = instance.plugin_handle();
            let editor = handle.get_extension::<PluginGui>().context("missing GUI")?;
            let api = editor.get_preferred_api(&handle).context("no window API")?;
            editor.create(&handle, api)?;
            // SAFETY: Window and parent stay alive until after destroy.
            unsafe {
                editor.set_parent(&handle, window.clap())?;
            }
            editor.show(&handle)?;
            window.verify_child()?;
            #[cfg(target_os = "linux")]
            if rate == 44100. {
                crate::verify_controls(&window)?;
            }
            #[cfg(target_os = "linux")]
            let before = window.plot(crate::PLOT)?;
            process(&mut instance, rate)?;
            #[cfg(target_os = "linux")]
            window.verify_update(crate::PLOT, &before)?;
            let handle = instance.plugin_handle();
            let editor = handle.get_extension::<PluginGui>().context("missing GUI")?;
            for (w, h) in crate::RESIZES {
                let size = GuiSize {
                    width: w.into(),
                    height: h.into(),
                };
                editor.set_size(&handle, size)?;
                window.resize_and_verify(w, h)?;
                ensure!(editor.get_size(&handle) == Some(size));
            }
            editor.hide(&handle)?;
            editor.destroy(&handle);
            window.detached()?;
        }
    }
    println!(
        "CLAP passed at {} rates in both precisions. Window checks {gui}",
        RATES.len()
    );
    Ok(())
}

fn process(instance: &mut PluginInstance<Host>, rate: f64) -> Result<()> {
    let mut processor = instance
        .activate(
            |_, ()| (),
            PluginAudioConfiguration {
                sample_rate: rate,
                min_frames_count: 1,
                max_frames_count: N as u32,
            },
        )?
        .start_processing()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let handle = instance.plugin_handle();
    let latency = handle
        .get_extension::<PluginLatency>()
        .context("missing latency")?;
    ensure!(latency.get(&handle) == 0);
    for double in [false, true] {
        let mut inputs = AudioPorts::with_capacity(2, 1);
        let mut outputs = AudioPorts::with_capacity(2, 1);
        let mut f64_input = samples();
        let mut f32_input = f64_input.map(|c| c.map(|s| s as f32));
        let mut f64_out = [[f64::NAN; N]; 2];
        let mut f32_out = [[f32::NAN; N]; 2];
        let (source, mut destination) = if double {
            let source = inputs.with_input_buffers([AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f64_input_only(
                    f64_input
                        .iter_mut()
                        .map(|c| InputChannel::variable(&mut c[..])),
                ),
            }]);
            let destination = outputs.with_output_buffers([AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f64_output_only(
                    f64_out.iter_mut().map(|c| &mut c[..]),
                ),
            }]);
            (source, destination)
        } else {
            let source = inputs.with_input_buffers([AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_input_only(
                    f32_input
                        .iter_mut()
                        .map(|c| InputChannel::variable(&mut c[..])),
                ),
            }]);
            let destination = outputs.with_output_buffers([AudioPortBuffer {
                latency: 0,
                channels: AudioPortBufferType::f32_output_only(
                    f32_out.iter_mut().map(|c| &mut c[..]),
                ),
            }]);
            (source, destination)
        };
        processor.process(
            &source,
            &mut destination,
            &InputEvents::empty(),
            &mut OutputEvents::void(),
            None,
            None,
        )?;
        if double {
            ensure!(f64_input.map(|c| c.map(f64::to_bits)) == f64_out.map(|c| c.map(f64::to_bits)));
        } else {
            ensure!(f32_input.map(|c| c.map(f32::to_bits)) == f32_out.map(|c| c.map(f32::to_bits)));
        }
    }
    instance.deactivate(processor.stop_processing());
    Ok(())
}
