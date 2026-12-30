//! Shared switch timing, encoder events, key tracking and LCD encoding.
use crate::Engine;

pub struct Action {
    pub at: u64,
    pub epoch: u32,
    pub index: u32,
    pub value: u16,
    pub velocity: u8,
}

#[derive(Default)]
pub struct Panel {
    pub notes: u32,
    // A press and release may arrive during one host callback. Let the
    // firmware scan a contact before releasing it, even for very short taps.
    held_until: [u64; 27],
    buttons_until: [u64; 14],
    pending: u64,
}

impl Panel {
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
    pub fn advance(&mut self, machine: &mut Engine, now: u64) {
        let mut bits = self.pending;
        while bits != 0 {
            let i = bits.trailing_zeros();
            bits &= bits - 1;
            if now >= *self.deadline(i) {
                machine.panel_key(i as u8, false, 0);
                self.pending &= !(1 << i);
            }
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

// v1: mode (0=raw, 1=RLE), 41 LED intensities, 2 reserved bytes, 27-bit key mask,
// then 240x240 little-endian RGB565. Fall back to raw for high-entropy screens.
pub fn encode(buf: &mut Vec<u8>, leds: &[u8; 41], notes: u32, lcd: &[u16]) {
    buf.clear();
    buf.extend_from_slice(&[1, 1]);
    buf.extend_from_slice(leds);
    buf.extend_from_slice(&[0, 0]); // Keep the v1 offsets for older panels.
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
