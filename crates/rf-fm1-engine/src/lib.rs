//! Native FM-1 engine. Machine::run may compile code and allocate.
//! Keep this module off the RackForge audio callback.
use anyhow::{Result, ensure};
use fm1_soc::{
    Board,
    machine::{Machine, Options},
    periph::Action,
    stock_from_package,
};

pub const RATE: usize = 44_100;
pub const MAX_PACKAGE_BYTES: usize = 4 * 1024 * 1024;
pub type Frame = [i16; 2];

/// Parse the container and check its target without executing firmware code.
pub fn accepts_firmware(package: &[u8]) -> bool {
    (1..=MAX_PACKAGE_BYTES).contains(&package.len())
        && std::panic::catch_unwind(|| {
            stock_from_package(package, None).is_ok_and(|stock| stock.board == Board::Fm1)
        })
        .unwrap_or(false)
}

pub struct Engine {
    machine: Machine,
    cursor: usize,
    identity: String,
}

impl Engine {
    pub fn boot(package: &[u8], jit: bool) -> Result<Self> {
        Self::boot_at(package, jit, 240)
    }

    pub fn boot_at(package: &[u8], jit: bool, mhz: u64) -> Result<Self> {
        ensure!((40..=240).contains(&mhz), "invalid machine clock");
        ensure!(
            (1..=MAX_PACKAGE_BYTES).contains(&package.len()),
            "invalid package size"
        );
        let stock = stock_from_package(package, None).map_err(anyhow::Error::msg)?;
        ensure!(stock.board == Board::Fm1, "expected an FM-1 package");
        let identity = stock.identity.clone();
        let machine = Machine::from_stock(
            stock,
            &Options {
                jit,
                mhz,
                ..Options::default()
            },
        );
        Ok(Self {
            machine,
            cursor: 0,
            identity,
        })
    }

    /// Virtual DMA misses, independent of the host audio queue.
    pub fn starved_halves(&self) -> u64 {
        self.machine.soc.refill.starved
    }

    /// Guest instruction counters. CPU1 may stay in reset for an entire patch.
    pub fn instruction_counts(&self) -> [u64; 2] {
        [
            self.machine.cpu.insn_count,
            self.machine.cpu1.as_ref().map_or(0, |c| c.insn_count),
        ]
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub fn display_rgb565(&self) -> &[u16] {
        &self.machine.soc.lcd.fb
    }

    /// Hardware matrix IDs 0..13 are switches, 14..40 the F3..G5 keys.
    pub fn panel_key(&mut self, id: u8, down: bool, velocity: u8) {
        if id > 40 {
            return;
        }
        let io = &mut self.machine.soc.periph;
        if down && id >= 14 {
            io.apply(&Action::KeyVel { vel: velocity });
        }
        io.apply(&Action::Key { id, down });
    }

    pub fn panel_turn(&mut self, enc: u8, clicks: i32) {
        if enc < 7 {
            self.machine.soc.periph.apply(&Action::Enc { enc, clicks });
        }
    }

    pub fn panel_master(&mut self, value: u16) {
        self.machine.soc.periph.apply(&Action::Adc {
            ch: 4,
            value: value.min(1023),
        });
    }

    pub fn panel_leds(&mut self) -> [u8; 41] {
        self.machine
            .soc
            .periph
            .led_shown()
            .map(|v| (v * 255.).round() as u8)
    }

    /// Feed a whole message or leave the emulated UART unchanged.
    pub fn send_midi(&mut self, bytes: &[u8]) -> bool {
        let io = &mut self.machine.soc.periph;
        if io.midi_room() < bytes.len() {
            return false;
        }
        for &b in bytes {
            io.apply(&Action::Midi { b });
        }
        true
    }

    /// Submit a complete note message to the emulated DIN jack, in machine time.
    pub fn schedule_note(
        &mut self,
        delay_ms: u32,
        channel: u8,
        key: u8,
        velocity: u8,
    ) -> Result<()> {
        ensure!(
            (1..=16).contains(&channel) && key < 128 && velocity < 128,
            "invalid MIDI note"
        );
        let io = &mut self.machine.soc.periph;
        let tick = io.cycles + io.hz / 1000 * u64::from(delay_ms);
        let command = if velocity == 0 { 0x80 } else { 0x90 };
        for b in [command | (channel - 1), key, velocity] {
            io.schedule(tick, Action::Midi { b });
        }
        Ok(())
    }

    /// Keep the unused part of each DMA burst for the next caller, even when
    /// the host block size does not divide the firmware's buffer size.
    pub fn render(&mut self, mut out: &mut [Frame]) -> Result<()> {
        while !out.is_empty() {
            let audio = &mut self.machine.soc.periph.audio;
            if self.cursor == audio.len() {
                self.cursor = 0;
                audio.clear();
                let start = self.machine.soc.periph.ms();
                while self.machine.soc.periph.audio.is_empty() {
                    self.machine.run(20_000).map_err(anyhow::Error::msg)?;
                    ensure!(
                        self.machine.soc.periph.ms() - start < 10_000,
                        "no audio for 10 emulated seconds"
                    );
                }
                continue;
            }
            let (pending, tail) = audio[self.cursor..].as_chunks::<2>();
            ensure!(tail.is_empty(), "incomplete stereo frame");
            let count = out.len().min(pending.len());
            out[..count].copy_from_slice(&pending[..count]);
            self.cursor += 2 * count;
            out = &mut out[count..];
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_packages() {
        assert!(Engine::boot(&[], false).is_err());
        assert!(Engine::boot(&[0; 128], false).is_err());
        assert!(Engine::boot(&vec![0; MAX_PACKAGE_BYTES + 1], false).is_err());
    }
}
