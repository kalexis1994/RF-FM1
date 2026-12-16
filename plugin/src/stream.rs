//! Only the worker touches emulator memory, the JIT and the resampler.
use crate::panel::{Action, Panel, Sink};
use anyhow::{Result, ensure};
use rackforge_plugin_api::abi::MidiEventV1;
use rf_fm1_engine::{Engine, RATE};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::*},
    },
    thread::{self, JoinHandle},
};

type Stereo = [f32; 2];
const BURST: usize = 64;
const MAX_QUEUE: usize = 32768;

struct Shared {
    stop: AtomicBool,
    epoch: AtomicU32,
    target: AtomicUsize,
    clock: AtomicU32,
    master: AtomicU32,
    misses: AtomicU32,
    ready: AtomicU32,
    progress: AtomicU32,
    failed: AtomicBool,
}
struct Message {
    at: u64,
    epoch: u32,
    data: [u8; 3],
    len: usize,
}
type Sample = (u32, Stereo);

struct Resampler {
    rate: u32,
    phase: u32,
    pair: [[i16; 2]; 2],
}
impl Resampler {
    fn next(&mut self, engine: &mut Engine) -> Result<Stereo> {
        while self.phase >= self.rate {
            self.phase -= self.rate;
            self.pair[0] = self.pair[1];
            engine.render(&mut self.pair[1..])?;
        }
        let t = self.phase as f32 / self.rate as f32;
        self.phase += RATE as u32;
        Ok(std::array::from_fn(|ch| {
            let a = self.pair[0][ch] as f32;
            (a + t * (self.pair[1][ch] as f32 - a)) / 32768.
        }))
    }
}

fn worker(
    fw: &[u8],
    factory: bool,
    rate: u32,
    shared: &Shared,
    mut events: Consumer<Message>,
    mut audio: Producer<Sample>,
    mut actions: Consumer<Action>,
    sink: Option<Sink>,
) -> Result<()> {
    let mut panel = Panel::default();
    panel.sink = sink;
    let mut epoch = 0;
    let mut engine = None;
    let mut resampler = Resampler {
        rate,
        phase: 0,
        pair: [[0; 2]; 2],
    };
    let mut produced = 0u64;
    'render: while !shared.stop.load(Acquire) {
        let request = shared.epoch.load(Acquire);
        if epoch != request {
            shared.misses.store(0, Relaxed);
            let mut next = Engine::boot_at(fw, true, shared.clock.load(Acquire).into())?;
            let mut discard = [[0; 2]; 441];
            // Exercise Felucca's voice allocation, pitch bend and release paths
            // while the JIT can still compile without a playback deadline.
            for i in 0..430 {
                if shared.stop.load(Acquire) {
                    return Ok(());
                }
                if shared.epoch.load(Acquire) != request {
                    continue 'render;
                }
                if factory && (i == 160 || i == 184) {
                    let status = if i == 160 { 0x90 } else { 0x80 };
                    for key in [48, 52, 55, 60] {
                        ensure!(next.send_midi(&[status, key, 96]), "warmup MIDI overflow");
                    }
                    ensure!(
                        next.send_midi(&[0xe0, 0, if i == 160 { 68 } else { 64 }]),
                        "warmup bend overflow"
                    );
                }
                next.render(&mut discard)?;
                if i % 5 == 0 {
                    shared.progress.store(1 + i * 98 / 430, Relaxed);
                }
            }
            next.render(&mut resampler.pair)?;
            resampler.phase = 0;
            panel.reset();
            next.panel_master(shared.master.load(Acquire) as u16);
            engine = Some(next);
            epoch = request;
            produced = 0;
        }
        let fill = MAX_QUEUE - audio.slots();
        let need = shared.target.load(Acquire).saturating_sub(fill);
        if need == 0 {
            shared.progress.store(100, Relaxed);
            shared.ready.store(epoch, Release);
            // A token sent before park() is retained. No polling timer on
            // the producer, including when the host suspends this instrument.
            thread::park();
            continue;
        }
        let machine = engine.as_mut().expect("first epoch starts at one");
        let mut n = need.min(BURST);
        while let Ok(action) = actions.peek() {
            if action.epoch == epoch && action.at > produced {
                n = n.min((action.at - produced) as usize);
                break;
            }
            if action.epoch != epoch && action.epoch == shared.epoch.load(Acquire) {
                break;
            }
            let action = actions.pop().expect("single reader");
            if action.epoch == epoch {
                panel.apply(machine, action, produced, rate);
            }
        }
        panel.advance(machine, produced, rate);
        // The host publishes this block's MIDI before releasing the audio
        // slots. Subsequent events cannot be due inside the reserved span.
        while let Ok(msg) = events.peek() {
            if msg.epoch == epoch {
                if msg.at > produced {
                    n = n.min((msg.at - produced) as usize);
                    break;
                }
                panel.midi(msg.data);
                ensure!(machine.send_midi(&msg.data[..msg.len]), "UART overflow");
            } else if msg.epoch == shared.epoch.load(Acquire) {
                break;
            }
            let _ = events.pop();
        }
        let mut batch = [(epoch, [0.; 2]); BURST];
        for (_, dst) in &mut batch[..n] {
            *dst = resampler.next(machine)?;
        }
        let (_, remainder) = audio.push_partial_slice(&batch[..n]);
        ensure!(remainder.is_empty(), "audio queue overflow");
        produced += n as u64;
        shared.misses.store(
            machine.starved_halves().min(u32::MAX as u64) as u32,
            Relaxed,
        );
    }
    Ok(())
}

#[derive(Default)]
struct Probe {
    quiet: u32,
    pending: Option<u32>,
    last: f64,
    count: u32,
}
impl Probe {
    // Ignore overlapping attacks and tails. A gap invalidates the current observation.
    fn sample(&mut self, rate: u32, attack: bool, frame: Stereo) {
        if attack {
            self.pending = (self.pending.is_none() && self.quiet >= rate / 10).then_some(0);
            self.quiet = 0;
        }
        if frame[0].abs().max(frame[1].abs()) >= 0.001 {
            self.quiet = 0;
            if let Some(delay) = self.pending.take() {
                self.last = delay as f64 * 1000. / rate as f64;
                self.count = self.count.saturating_add(1);
            }
        } else {
            self.quiet = self.quiet.saturating_add(1);
            self.pending = self.pending.and_then(|n| (n < rate / 2).then_some(n + 1));
        }
    }
}

pub struct Stream {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    events: Producer<Message>,
    actions: Producer<Action>,
    audio: Consumer<Sample>,
    rate: u32,
    epoch: u32,
    taken: u64,
    last_due: u64,
    probe: Probe,
    refilling: bool,
    pub gaps: u32,
    pub notes: u32,
    pub dropped: u32,
    pub block: usize,
}

impl Stream {
    pub fn start(
        fw: Arc<[u8]>,
        factory: bool,
        rate: u32,
        lead: u8,
        mhz: u32,
        master: u16,
        sink: Option<Sink>,
    ) -> Result<Self> {
        ensure!((22050..=192000).contains(&rate), "unsupported rate");
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            clock: AtomicU32::new(mhz),
            master: AtomicU32::new(master.into()),
            misses: AtomicU32::new(0),
            epoch: AtomicU32::new(1),
            ready: AtomicU32::new(0),
            progress: AtomicU32::new(0),
            failed: AtomicBool::new(false),
            target: AtomicUsize::new(rate as usize * lead as usize / 1000),
        });
        let (events, rx) = RingBuffer::new(1024);
        let (actions, ui) = RingBuffer::new(256);
        let (tx, audio) = RingBuffer::new(MAX_QUEUE);
        let state = shared.clone();
        let handle = thread::Builder::new()
            .name("RF-FM1".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                #[cfg(windows)]
                {
                    use windows_sys::Win32::System::Threading::{
                        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
                    };
                    // Only the producer gets a small priority boost. It yields when full.
                    // SAFETY: the pseudo-handle refers to this live thread.
                    unsafe {
                        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                    }
                }
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    worker(&fw, factory, rate, &state, rx, tx, ui, sink)
                }));
                if !matches!(result, Ok(Ok(()))) {
                    state.failed.store(true, Release);
                }
            })?;
        Ok(Self {
            shared,
            thread: Some(handle),
            events,
            actions,
            audio,
            rate,
            epoch: 1,
            taken: 0,
            last_due: 0,
            probe: Probe::default(),
            refilling: false,
            gaps: 0,
            notes: 0,
            dropped: 0,
            block: 0,
        })
    }

    fn wake(&self) {
        if let Some(worker) = &self.thread {
            worker.thread().unpark();
        }
    }

    pub fn control(&mut self, index: u32, value: u16, velocity: u8, frame: u32) -> bool {
        if index == 12 {
            self.shared.master.store(value.into(), Release);
        }
        if self
            .actions
            .push(Action {
                at: self.taken + self.shared.target.load(Relaxed) as u64 + u64::from(frame),
                epoch: self.epoch,
                index,
                value,
                velocity,
            })
            .is_err()
        {
            // Never leave a contact down after losing a release.
            self.reset();
            return false;
        }
        true
    }

    pub fn change_clock(&mut self, mhz: u32) {
        self.shared.clock.store(mhz, Release);
        self.reset();
    }

    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1).max(1);
        self.refilling = false;
        self.taken = 0;
        self.last_due = 0;
        self.probe = Probe::default();
        self.shared.progress.store(0, Relaxed);
        self.shared.epoch.store(self.epoch, Release);
        self.wake();
    }

    pub fn meter(&self, index: u32) -> f64 {
        match index {
            1 => self.probe.last,
            2 => self.probe.count as f64,
            3 => self.gaps as f64,
            4 => self.notes as f64,
            5 => self.rate as f64,
            6 => self.block as f64,
            7 => {
                if self.shared.failed.load(Acquire) {
                    2.
                } else if self.shared.ready.load(Acquire) == self.epoch {
                    1.
                } else {
                    0.
                }
            }
            8 => self.dropped as f64,
            9 => self.shared.target.load(Acquire) as f64 * 1000. / self.rate as f64,
            77 => self.shared.progress.load(Relaxed) as f64,
            11 => self.shared.misses.load(Relaxed) as f64,
            _ => 0.,
        }
    }

    pub fn process(&mut self, output: &mut [Stereo], midi: &[MidiEventV1], lead: u8) {
        self.block = output.len();
        let target = (self.rate as usize * lead as usize / 1000)
            .max(self.block)
            .min(MAX_QUEUE);
        let changed = self.shared.target.load(Relaxed) != target;
        if changed {
            self.shared.target.store(target, Release);
        }
        let mut discarded = false;
        // Stale samples after a reset belong to the old machine.
        while self
            .audio
            .peek()
            .is_ok_and(|(epoch, _)| *epoch != self.epoch)
        {
            let _ = self.audio.pop();
            discarded = true;
        }
        if self.shared.failed.load(Acquire) {
            output.fill([0.; 2]);
            self.dropped = self.dropped.saturating_add(midi.len() as u32);
            return;
        }
        for e in midi {
            let Some((data, len)) = channel_message(e) else {
                continue;
            };
            if data[0] == 0x90 && data[2] > 0 {
                self.notes = self.notes.saturating_add(1);
            }
            // Do not reorder a release ahead of an attack when reducing lead.
            self.last_due = self
                .last_due
                .max(self.taken + target as u64 + e.frame as u64);
            if self
                .events
                .push(Message {
                    at: self.last_due,
                    epoch: self.epoch,
                    data,
                    len,
                })
                .is_err()
            {
                self.dropped = self.dropped.saturating_add(1);
                self.reset();
                output.fill([0.; 2]);
                return;
            }
        }
        if self.meter(7) != 1. {
            if self.refilling {
                self.gaps = self.gaps.saturating_add(1);
            }
            if changed || discarded {
                self.wake();
            }
            output.fill([0.; 2]);
            return;
        }
        let mut next = 0;
        let available = self.audio.slots().min(output.len());
        // Publish one read index per block. The producer can refill while
        // the callback measures the onset in the host-owned output buffer.
        if let Ok(chunk) = self.audio.read_chunk(available) {
            let (left, right) = chunk.as_slices();
            for (dst, (_, frame)) in output.iter_mut().zip(left.iter().chain(right)) {
                *dst = *frame;
            }
            chunk.commit_all();
        } else {
            // This consumer is the sole reader. Only the producer can add frames.
            unreachable!("available frames were reserved");
        }
        self.taken += available as u64;
        self.refilling = available < output.len();
        if self.refilling {
            output[available..].fill([0.; 2]);
            self.gaps = self.gaps.saturating_add(1);
            self.shared.ready.store(0, Release);
        }
        self.wake();
        for (i, frame) in output[..available].iter().copied().enumerate() {
            let mut attack = false;
            while next < midi.len() && midi[next].frame as usize <= i {
                attack |= channel_message(&midi[next])
                    .is_some_and(|(data, _)| data[0] == 0x90 && data[2] > 0);
                next += 1;
            }
            self.probe.sample(self.rate, attack, frame);
        }
        if available < output.len() {
            self.probe.pending = None;
            self.probe.quiet = 0;
        }
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.shared.stop.store(true, Release);
        self.wake();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn channel_message(e: &MidiEventV1) -> Option<([u8; 3], usize)> {
    let mut data = e.data;
    let len = match data[0] >> 4 {
        8..=11 | 14 => 3,
        12 | 13 => 2,
        _ => return None,
    };
    if e.length as usize != len || data[1..len].iter().any(|&b| b >= 128) {
        return None;
    }
    data[0] &= 0xf0; // Audition the same Felucca part from any keyboard channel.
    Some((data, len))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_onset_is_counted_in_frames() {
        let mut p = Probe::default();
        for _ in 0..4800 {
            p.sample(48000, false, [0.; 2]);
        }
        for i in 0..960 {
            p.sample(48000, i == 0, [0.0001; 2]);
        }
        p.sample(48000, false, [0., -0.0011]);
        assert_eq!((p.count, p.last), (1, 20.));
        p.sample(48000, true, [0.; 2]);
        p.sample(48000, false, [1.; 2]);
        assert_eq!(p.count, 1);
    }
    #[test]
    fn ignores_overlapping_attacks_and_timeouts() {
        let mut p = Probe {
            quiet: 4410,
            ..Default::default()
        };
        p.sample(44100, true, [0.; 2]);
        p.sample(44100, true, [0.; 2]);
        p.sample(44100, false, [1.; 2]);
        assert_eq!(p.count, 0);
        for _ in 0..4410 {
            p.sample(44100, false, [0.; 2]);
        }
        p.sample(44100, true, [0.; 2]);
        for _ in 0..22051 {
            p.sample(44100, false, [0.; 2]);
        }
        p.sample(44100, false, [1.; 2]);
        assert_eq!(p.count, 0);
    }
    #[test]
    fn maps_notes_and_sustain_to_part_one() {
        let mut event = MidiEventV1 {
            frame: 7,
            length: 3,
            data: [0x9f, 60, 99],
        };
        assert_eq!(channel_message(&event), Some(([0x90, 60, 99], 3)));
        event.data = [0xb2, 64, 127];
        assert_eq!(channel_message(&event), Some(([0xb0, 64, 127], 3)));
        event.data = [0x82, 60, 0];
        assert_eq!(channel_message(&event), Some(([0x80, 60, 0], 3)));
        event.length = 2;
        assert!(channel_message(&event).is_none());
    }
}
