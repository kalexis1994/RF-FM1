//! Single-threaded RackForge component. No filesystem, host imports or JIT.
mod audio;
mod controls;
mod firmware;

use audio::Resampler;
use controls::Settings;
use firmware::Firmware;
use rackforge_plugin_sdk::{MidiEvent, ParameterEvent, Processor, export_processor};
use rf_fm1_engine::{
    Engine,
    panel::{self, Panel},
};

#[derive(Default)]
pub struct Instrument {
    firmware: Firmware,
    engine: Option<Engine>,
    settings: Settings,
    panel: Panel,
    screen: Vec<u8>,
    resampler: Resampler,
    frame: u64,
    rate: u32,
    block: u32,
    notes: u32,
    dropped: u32,
    failures: u32,
    restart: bool,
    failed: bool,
}

impl Instrument {
    fn boot(&mut self) -> bool {
        // Free the old machine before reserving RAM for its replacement.
        self.engine = None;
        self.restart = false;
        self.frame = 0;
        self.panel = Panel::default();
        self.resampler = Resampler::default();
        let Ok(mut engine) =
            Engine::boot_at(&self.firmware.data, false, self.settings.clock.into())
        else {
            self.failed = true;
            return false;
        };
        // The first DMA refill includes firmware initialization. Complete it
        // during preparation so the first audio block only pays for playback.
        let mut warmup = [[0; 2]; 441];
        for _ in 0..10 {
            if engine.render(&mut warmup).is_err() {
                self.failed = true;
                return false;
            }
        }
        engine.panel_master(self.settings.master);
        self.engine = Some(engine);
        self.failed = false;
        true
    }

    fn midi(&mut self, event: MidiEvent) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        if !(1..=3).contains(&event.length)
            || !engine.send_midi(&event.data[..event.length as usize])
        {
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        self.panel.midi(event.data);
        if event.data[0] & 0xf0 == 0x90 && event.data[2] != 0 {
            self.notes = self.notes.saturating_add(1);
        }
    }
}

impl Processor for Instrument {
    fn begin_resource(&mut self, id: &str, size: u64) -> bool {
        self.firmware.begin(id, size)
    }
    fn write_resource(&mut self, offset: u64, data: &[u8]) -> bool {
        self.firmware.write(offset, data)
    }
    fn end_resource(&mut self) -> bool {
        if !self.firmware.finish() {
            return false;
        }
        self.restart = true;
        true
    }
    fn prepare(&mut self, rate: f64, _: u32, inputs: u32, outputs: u32) -> bool {
        if !(22050.0..=192000.).contains(&rate) || inputs != 0 || outputs != 2 {
            return false;
        }
        self.rate = rate.round() as u32;
        self.boot()
    }
    fn set_parameter(&mut self, index: u32, value: f64) -> bool {
        if !self.control(index, value) {
            return false;
        }
        !self.restart || self.rate == 0 || self.boot()
    }
    fn get_parameter(&self, index: u32) -> Option<f64> {
        self.read(index)
    }
    fn load_preset(&mut self, id: &str) -> bool {
        id == "felucca"
    }
    fn reset(&mut self) {
        if self.rate != 0 {
            self.boot();
        }
    }

    fn save_state(&self, destination: &mut [u8]) -> Option<usize> {
        let s = &self.settings;
        let [low, high] = s.master.to_le_bytes();
        destination
            .get_mut(..6)?
            .copy_from_slice(&[3, s.lead, s.clock, low, high, s.velocity]);
        Some(6)
    }
    fn load_state(&mut self, data: &[u8]) -> bool {
        let (lead, clock, master, velocity) = match *data {
            [1, lead] => (lead, 42, 900, 100),
            [2, lead, clock] => (lead, clock, 900, 100),
            [3, lead, clock, low, high, velocity] => {
                (lead, clock, u16::from_le_bytes([low, high]), velocity)
            }
            _ => return false,
        };
        if !(6..=48).contains(&lead)
            || !(40..=240).contains(&clock)
            || master > 1023
            || !(1..=127).contains(&velocity)
        {
            return false;
        }
        self.control(0, lead.into())
            && self.set_parameter(10, clock.into())
            && self.control(12, master.into())
            && self.control(13, velocity.into())
    }

    fn process(
        &mut self,
        _: &[f32],
        output: &mut [f32],
        midi: &[MidiEvent],
        parameters: &[ParameterEvent],
        frames: u32,
        _: u32,
        _: u32,
    ) {
        output.fill(0.);
        self.block = frames;
        let mut events = midi.iter().peekable();
        let mut edits = parameters.iter().peekable();
        let mut pos = 0;
        while pos < frames {
            while let Some(edit) = edits.next_if(|edit| edit.frame <= pos) {
                // Clock changes and reboots are control-plane operations.
                if !matches!(edit.index, 10 | 69) {
                    self.control(edit.index, edit.value);
                }
            }
            if self.failed {
                return;
            }
            while let Some(event) = events.next_if(|event| event.frame <= pos) {
                self.midi(*event);
            }
            let end = (pos + 64)
                .min(frames)
                .min(events.peek().map_or(frames, |m| m.frame))
                .min(edits.peek().map_or(frames, |p| p.frame));
            let Some(engine) = &mut self.engine else {
                return;
            };
            self.panel.advance(engine, self.frame);
            if !self.resampler.render(
                engine,
                self.rate,
                &mut output[pos as usize * 2..end as usize * 2],
            ) {
                self.failures = self.failures.saturating_add(1);
                self.failed = true;
                return;
            }
            self.frame += u64::from(end - pos);
            pos = end;
        }
    }
}

export_processor!(
    Instrument,
    max_frames = 4096,
    max_input_channels = 0,
    max_output_channels = 2,
    max_midi_events = 256,
    max_parameter_events = 256,
    max_transfer_bytes = 131072
);

/// Optional snapshot, read only on a control request between render calls.
#[unsafe(no_mangle)]
pub extern "C" fn rackforge_panel_snapshot() -> i32 {
    // SAFETY: wasm-v1 serializes entry points per instance, including transfer access.
    let Some(synth) = (unsafe { rf_slot() }).processor_mut() else {
        return 0;
    };
    let Some(engine) = &mut synth.engine else {
        return 0;
    };
    panel::encode(
        &mut synth.screen,
        &engine.panel_leds(),
        synth.panel.notes,
        engine.display_rgb565(),
    );
    let n = synth.screen.len();
    let Some(buffer) = (unsafe { rf_transfer() }).get_mut(..n) else {
        return 0;
    };
    buffer.copy_from_slice(&synth.screen);
    n as i32
}
