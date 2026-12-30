use rf_fm1_engine::{Engine, Frame, RATE};

/// Keep the phase across blocks. Never pull source frames past a MIDI or panel event.
#[derive(Default)]
pub struct Resampler {
    pair: [Frame; 2],
    phase: u32,
}

impl Resampler {
    pub fn render(&mut self, engine: &mut Engine, rate: u32, output: &mut [f32]) -> bool {
        let frames = output.len() / 2;
        debug_assert!((1..=64).contains(&frames));
        let mut source = [[0; 2]; 128];
        let count = (self.phase + RATE as u32 * (frames as u32 - 1)) / rate;
        if engine.render(&mut source[..count as usize]).is_err() {
            return false;
        }
        let mut samples = source.into_iter();
        for stereo in output.as_chunks_mut::<2>().0 {
            while self.phase >= rate {
                self.phase -= rate;
                self.pair = [self.pair[1], samples.next().unwrap()];
            }
            let fraction = self.phase as f32 / rate as f32;
            for (channel, sample) in stereo.iter_mut().enumerate() {
                let previous = f32::from(self.pair[0][channel]);
                let next = f32::from(self.pair[1][channel]);
                *sample = (previous + (next - previous) * fraction) / 32768.;
            }
            self.phase += RATE as u32;
        }
        true
    }
}
