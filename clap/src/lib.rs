//! Native CLAP shell. Activation moves the preallocated meter onto the audio
//! thread. Only its read side and the editor preferences stay on the main thread.
// Clack exports the ABI symbol. Its macro supplies the symbol's own lint scope.
#[cfg_attr(not(test), forbid(unsafe_code))]
mod audio;
#[forbid(unsafe_code)]
mod gui;

use airwindows_clap_core::Child;
use audio::Processor;
use clack_extensions::{
    audio_ports::{
        AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts,
        PluginAudioPortsImpl,
    },
    gui::PluginGui,
    latency::{PluginLatency, PluginLatencyImpl},
    state::{PluginState, PluginStateImpl},
    track_info::{HostTrackInfo, PluginTrackInfo, PluginTrackInfoImpl, TrackInfoBuffer},
};
use clack_plugin::{
    plugin::features,
    prelude::*,
    stream::{InputStream, OutputStream},
};
use rs_meter::{ID, Meter, NAME, VENDOR};
use rs_meter_editor::{Editor, STATE_SIZE, Session};
use std::{
    cell::{Cell, RefCell},
    io::{Read, Write},
};

struct RsMeter;

struct Main<'a> {
    host: RefCell<HostMainThreadHandle<'a>>,
    meter: Cell<Option<Meter>>,
    session: Session,
    gui: Child<(), Editor>,
}

impl<'a> PluginMainThread<'a, ()> for Main<'a> {}

impl Plugin for RsMeter {
    type Shared<'a> = ();
    type MainThread<'a> = Main<'a>;
    type AudioProcessor<'a> = Processor;

    fn declare_extensions(builder: &mut PluginExtensions<'_, Self>, _: Option<&()>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginLatency>()
            .register::<PluginState>()
            .register::<PluginTrackInfo>()
            .register::<PluginGui>();
    }
}

impl DefaultPluginFactory for RsMeter {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(ID, NAME)
            .with_vendor(VENDOR)
            .with_version(env!("CARGO_PKG_VERSION_MAJOR"))
            .with_url(env!("CARGO_PKG_REPOSITORY"))
            .with_features([features::AUDIO_EFFECT, features::ANALYZER, features::STEREO])
    }

    fn new_shared(_: HostSharedHandle<'_>) -> Result<(), PluginError> {
        Ok(())
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        _: &'a (),
    ) -> Result<Main<'a>, PluginError> {
        let meter = Meter::default();
        let session = Session::new(meter.monitor());
        Ok(Main {
            host: RefCell::new(host),
            meter: Cell::new(Some(meter)),
            session,
            gui: Child::default(),
        })
    }
}

impl PluginLatencyImpl for Main<'_> {
    fn get(&self) -> u32 {
        0
    }
}

impl PluginAudioPortsImpl for Main<'_> {
    fn count(&self, _: bool) -> u32 {
        1
    }

    fn get(&self, index: u32, input: bool, writer: &mut AudioPortInfoWriter<'_>) {
        if index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(0),
                name: if input { b"Input" } else { b"Output" },
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN
                    | AudioPortFlags::SUPPORTS_64BITS
                    | AudioPortFlags::REQUIRES_COMMON_SAMPLE_SIZE,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: Some(ClapId::new(0)),
            });
        }
    }
}

impl PluginTrackInfoImpl for Main<'_> {
    fn changed(&self) {
        let Ok(mut host) = self.host.try_borrow_mut() else {
            return;
        };
        let mut buffer = TrackInfoBuffer::new();
        let accent = host
            .get_extension::<HostTrackInfo>()
            .and_then(|ext| ext.get(&mut host, &mut buffer))
            .and_then(|info| info.color())
            .filter(|color| color.alpha > 0)
            .map(|color| u32::from_be_bytes([0, color.red, color.green, color.blue]));
        self.session.set_accent(accent);
    }
}

impl PluginStateImpl for Main<'_> {
    fn save(&self, out: &mut OutputStream<'_>) -> Result<(), PluginError> {
        out.write_all(&self.session.state())?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream<'_>) -> Result<(), PluginError> {
        let mut bytes = [0; STATE_SIZE];
        input.read_exact(&mut bytes)?;
        self.session
            .restore(&bytes)
            .ok_or(PluginError::Message("invalid rsMeter state"))?;
        Ok(())
    }
}

clack_export_entry!(SinglePluginEntry::<RsMeter>);
