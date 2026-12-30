use crate::Instrument;
use rf_fm1_engine::panel::Action;

pub struct Settings {
    pub lead: u8,
    pub clock: u8,
    pub master: u16,
    pub velocity: u8,
    pub positions: [u8; 7],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lead: 16,
            clock: 42,
            master: 900,
            velocity: 100,
            positions: [64; 7],
        }
    }
}

impl Instrument {
    pub fn control(&mut self, index: u32, value: f64) -> bool {
        if value.fract() != 0. || !(0.0..=1023.).contains(&value) {
            return false;
        }
        let value = value as u16;
        let (command, count) = match index {
            0 if (6..=48).contains(&value) => {
                self.settings.lead = value as u8;
                return true;
            }
            10 if (40..=240).contains(&value) => {
                if self.settings.clock != value as u8 {
                    self.settings.clock = value as u8;
                    self.restart = true;
                }
                return true;
            }
            12 => {
                self.settings.master = value;
                (index, value)
            }
            13 if (1..=127).contains(&value) => {
                self.settings.velocity = value as u8;
                return true;
            }
            14..=68 if value <= 1 => (index, value),
            69 if value <= 1 => {
                self.restart |= value == 1;
                return true;
            }
            70..=76 if value <= 127 => {
                let previous = &mut self.settings.positions[(index - 70) as usize];
                let delta = i32::from(value) - i32::from(*previous);
                if delta == 0 {
                    return true;
                }
                *previous = value as u8;
                (
                    55 + 2 * (index - 70) + u32::from(delta > 0),
                    delta.unsigned_abs() as u16,
                )
            }
            _ => return false,
        };
        if let Some(engine) = &mut self.engine {
            let action = Action {
                index: command,
                value: count,
                velocity: self.settings.velocity,
                at: self.frame,
                epoch: 0,
            };
            self.panel.apply(engine, action, self.frame, self.rate);
        }
        true
    }

    pub fn read(&self, index: u32) -> Option<f64> {
        let settings = &self.settings;
        let value = match index {
            0 => u32::from(settings.lead),
            1 | 2 | 9 | 14..=69 => 0,
            3 => self.failures,
            4 => self.notes,
            5 => self.rate,
            6 => self.block,
            7 => {
                if self.failed {
                    2
                } else {
                    u32::from(self.engine.is_some())
                }
            }
            8 => self.dropped,
            10 => u32::from(settings.clock),
            11 => self
                .engine
                .as_ref()
                .map_or(0, |e| e.starved_halves() as u32),
            12 => u32::from(settings.master),
            13 => u32::from(settings.velocity),
            70..=76 => u32::from(settings.positions[(index - 70) as usize]),
            77 => {
                if self.engine.is_some() && !self.failed {
                    100
                } else {
                    0
                }
            }
            78 => self.firmware.id,
            _ => return None,
        };
        Some(f64::from(value))
    }
}
