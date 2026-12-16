//! Owned entirely by the emulator worker. No renderer touches emulated memory.
use rackforge_plugin_api::abi::PublishPanelFnV1;
use rf_fm1_engine::Engine;
use std::ffi::c_void;

#[derive(Clone, Copy)]
pub struct Sink {
    pub context: *mut c_void,
    pub publish: PublishPanelFnV1,
}
// SAFETY: the panel ABI explicitly permits the worker to use the host context
// until destroy. Stream::drop joins it before letting the host reclaim it.
unsafe impl Send for Sink {}

pub struct Action {
    pub at: u64,
    pub epoch: u32,
    pub index: u32,
    pub value: u16,
    pub velocity: u8,
}

#[derive(Default)]
pub struct Panel {
    pub sink: Option<Sink>,
    bytes: Vec<u8>,
    peaks: [f32; 2],
    notes: u32,
    last_poll: u64,
    // A press and release may arrive during one host callback. Let the
    // firmware scan a contact before releasing it, even for very short taps.
    held_until: [u64; 27],
    buttons_until: [u64; 14],
    pending: u64,
}

impl Panel {
    pub fn reset(&mut self) {
        let bytes = std::mem::take(&mut self.bytes);
        *self = Self {
            sink: self.sink,
            bytes,
            ..Self::default()
        };
    }
    fn deadline(&mut self, id: u32) -> &mut u64 {
        if id < 14 {
            &mut self.buttons_until[id as usize]
        } else {
            &mut self.held_until[(id - 14) as usize]
        }
    }
    pub fn apply(&mut self, machine: &mut Engine, action: Action, now: u64, rate: u32) {
        match action.index {
            12 => machine.panel_master(action.value),
            14..=54 => {
                let id = action.index - 14;
                if action.value != 0 {
                    self.pending &= !(1 << id);
                    *self.deadline(id) = now + u64::from(rate) / 25;
                    machine.panel_key(id as u8, true, action.velocity);
                } else if now >= *self.deadline(id) {
                    machine.panel_key(id as u8, false, 0);
                } else {
                    self.pending |= 1 << id;
                }
            }
            55..=68 => machine.panel_turn(
                ((action.index - 55) / 2) as u8,
                i32::from(action.value) * if action.index % 2 == 1 { -1 } else { 1 },
            ),
            _ => {}
        }
    }
    pub fn advance(&mut self, machine: &mut Engine, now: u64, rate: u32) {
        let mut bits = self.pending;
        while bits != 0 {
            let i = bits.trailing_zeros();
            bits &= bits - 1;
            if now >= *self.deadline(i) {
                machine.panel_key(i as u8, false, 0);
                self.pending &= !(1 << i);
            }
        }
        let Some(sink) = self.sink else { return };
        if now - self.last_poll < u64::from(rate) / 30 {
            return;
        }
        self.last_poll = now;
        // SAFETY: see Sink. A demand query has no payload.
        if !unsafe { (sink.publish)(sink.context, std::ptr::null(), 0) } {
            return;
        }
        let leds = machine.panel_leds();
        encode(
            &mut self.bytes,
            &leds,
            self.peaks,
            self.notes,
            machine.display_rgb565(),
        );
        // SAFETY: all bytes remain live until the synchronous copy returns.
        if unsafe { (sink.publish)(sink.context, self.bytes.as_ptr(), self.bytes.len()) } {
            self.peaks = [0.; 2];
        }
    }
    pub fn observe(&mut self, frame: [f32; 2]) {
        for (peak, x) in self.peaks.iter_mut().zip(frame) {
            *peak = peak.max(x.abs());
        }
    }
    pub fn midi(&mut self, [status, key, v]: [u8; 3]) {
        match status {
            0x80 | 0x90 if (53..=79).contains(&key) => {
                let bit = 1 << (key - 53);
                if status == 0x90 && v > 0 {
                    self.notes |= bit;
                } else {
                    self.notes &= !bit;
                }
            }
            0xb0 if matches!(key, 120 | 123) => self.notes = 0,
            _ => {}
        }
    }
}

// v1: mode (0=raw, 1=RLE), 41 LED intensities, stereo peaks, 27-bit key mask,
// then 240x240 little-endian RGB565. Fall back to raw for high-entropy screens.
fn encode(buf: &mut Vec<u8>, leds: &[u8; 41], peaks: [f32; 2], notes: u32, lcd: &[u16]) {
    buf.clear();
    buf.extend_from_slice(&[1, 1]);
    buf.extend_from_slice(leds);
    buf.extend_from_slice(&peaks.map(|v| (v * 255.).round() as u8));
    buf.extend_from_slice(&notes.to_le_bytes());
    let header = buf.len();
    for run in lcd.chunk_by(|a, b| a == b) {
        if buf.len() - header + 4 >= lcd.len() * 2 {
            buf.truncate(header);
            buf[1] = 0;
            for p in lcd {
                buf.extend_from_slice(&p.to_le_bytes());
            }
            return;
        }
        buf.extend_from_slice(&(run.len() as u16).to_le_bytes());
        buf.extend_from_slice(&run[0].to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packet_size_and_fallback() {
        let mut v = Vec::new();
        encode(&mut v, &[0; 41], [1., 0.], 5, &vec![0xf800; 57600]);
        assert_eq!(v.len(), 53);
        assert_eq!(&v[43..], &[255, 0, 5, 0, 0, 0, 0, 225, 0, 248]);
        encode(
            &mut v,
            &[0; 41],
            [0.; 2],
            0,
            &(0..57600).collect::<Vec<_>>(),
        );
        assert_eq!((v[1], v.len()), (0, 115249));
        assert!(v.len() <= rackforge_plugin_api::abi::MAX_PANEL_BYTES);
    }
}
