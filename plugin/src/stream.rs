//! Only the worker touches emulator memory, the JIT and the source phase.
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

// A late Windows callback can be followed immediately by the next one.
// Reserve both for the two measured builds, rounded up to whole ms.
// Bound the extra floor for unusually large host blocks. As before,
// always accommodate one full callback and never exceed the ring.
fn queue_target(rate: u32, block: usize, lead: u8, two_blocks: bool) -> usize {
    let rate = rate as usize;
    let floor_ms = if two_blocks {
        (block * 2000).div_ceil(rate).min(24)
    } else {
        0
    };
    (rate * (lead as usize).max(floor_ms) / 1000)
        .max(block)
        .min(MAX_QUEUE)
}

// A single delayed render burst should not silence the whole lead.
// If another underrun follows soon, rebuild the full reserve instead
// of repeatedly restarting on too little audio.
#[cfg(feature = "pi4-jit")]
fn recovery_frames(target: usize, block: usize, played: u64, rate: u32) -> usize {
    if played < u64::from(rate) / 4 {
        target
    } else {
        target.min(block.saturating_mul(2).max(target.div_ceil(2)))
    }
}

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
// On the Pi the existing SPSC queue separates emulation from the
// final interpolation. The host gets all operands by value. It never
// locks, polls the emulator, advances its clock or reads past MIDI.
#[derive(Clone, Copy, Default)]
struct Interpolation {
    pair: [[i16; 2]; 2],
    phase: u32,
}

impl Interpolation {
    #[inline]
    fn stereo(self, rate: u32) -> Stereo {
        let t = self.phase as f32 / rate as f32;
        std::array::from_fn(|ch| {
            let a = self.pair[0][ch] as f32;
            (a + t * (self.pair[1][ch] as f32 - a)) / 32768.
        })
    }
}

#[cfg(feature = "pi4-jit")]
type Payload = Interpolation;
#[cfg(not(feature = "pi4-jit"))]
type Payload = Stereo;
type Sample = (u32, Payload);

#[inline]
fn finish(frame: Payload, _rate: u32) -> Stereo {
    #[cfg(feature = "pi4-jit")]
    {
        frame.stereo(_rate)
    }
    #[cfg(not(feature = "pi4-jit"))]
    {
        frame
    }
}

struct Resampler {
    rate: u32,
    phase: u32,
    pair: [[i16; 2]; 2],
}
impl Resampler {
    fn render(
        &mut self,
        out: &mut [Sample],
        fill: impl FnOnce(&mut [[i16; 2]]) -> Result<()>,
    ) -> Result<()> {
        if out.is_empty() {
            return Ok(());
        }
        // Request exactly the source samples needed up to the next event.
        // At the minimum host rate there can be two source samples per frame.
        let mut source = [[0; 2]; 2 * BURST];
        let count = (self.phase + RATE as u32 * (out.len() as u32 - 1)) / self.rate;
        fill(&mut source[..count as usize])?;
        let mut cursor = 0;
        for (_, dst) in out {
            while self.phase >= self.rate {
                self.phase -= self.rate;
                self.pair[0] = self.pair[1];
                self.pair[1] = source[cursor];
                cursor += 1;
            }
            let sample = Interpolation {
                pair: self.pair,
                phase: self.phase,
            };
            self.phase += RATE as u32;
            #[cfg(feature = "pi4-jit")]
            {
                *dst = sample;
            }
            #[cfg(not(feature = "pi4-jit"))]
            {
                *dst = sample.stereo(self.rate);
            }
        }
        debug_assert_eq!(cursor, count as usize);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warmup {
    None,
    Chord,
    ChordAndNote,
    Note,
    Drums,
}

impl Warmup {
    // Ten milliseconds of guest time per tick. Let the effects tails drain
    // before making the first samples available to the host.
    fn ticks(self) -> u32 {
        if self == Self::ChordAndNote { 580 } else { 430 }
    }

    fn tick(self, engine: &mut Engine, i: u32) -> Result<()> {
        let keys: &[u8] = match (self, i) {
            (Self::Chord | Self::ChordAndNote, 160 | 184) => &[48, 52, 55, 60],
            (Self::ChordAndNote, 235 | 253) => &[60],
            (Self::Note, 160 | 178) => {
                // Exercise one voice without changing the pitch wheel.
                let status = if i == 160 { 0x90 } else { 0x80 };
                ensure!(engine.send_midi(&[status, 60, 100]), "warmup MIDI overflow");
                return Ok(());
            }
            (Self::Drums, _) => {
                // X0X 1.3.1 only. Enable step 1, play, stop and clear the
                // same step again. No host control or save operation is sent.
                match i {
                    160 | 285 => engine.panel_key(14, true, 100),
                    172 | 297 => engine.panel_key(14, false, 0),
                    200 | 252 => engine.panel_key(12, true, 100),
                    212 | 264 => engine.panel_key(12, false, 0),
                    _ => (),
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        let (status, bend) = if matches!(i, 160 | 235) {
            (0x90, 68)
        } else {
            (0x80, 64)
        };
        for &key in keys {
            ensure!(engine.send_midi(&[status, key, 96]), "warmup MIDI overflow");
        }
        ensure!(engine.send_midi(&[0xe0, 0, bend]), "warmup bend overflow");
        Ok(())
    }
}

struct WorkerQueues {
    events: Consumer<Message>,
    audio: Producer<Sample>,
    actions: Consumer<Action>,
}

fn worker(
    fw: &[u8],
    warmup: Warmup,
    rate: u32,
    shared: &Shared,
    queues: WorkerQueues,
    sink: Option<Sink>,
) -> Result<()> {
    let WorkerQueues {
        mut events,
        mut audio,
        mut actions,
    } = queues;
    let mut panel = Panel::new(sink)?;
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
            // Exercise the known firmware's voice allocation, pitch bend and release paths
            // while the JIT can still compile without a playback deadline.
            for i in 0..warmup.ticks() {
                if shared.stop.load(Acquire) {
                    return Ok(());
                }
                if shared.epoch.load(Acquire) != request {
                    continue 'render;
                }
                warmup.tick(&mut next, i)?;
                next.render(&mut discard)?;
                if i % 5 == 0 {
                    shared.progress.store(1 + i * 98 / warmup.ticks(), Relaxed);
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
        let mut batch = [(epoch, Payload::default()); BURST];
        resampler.render(&mut batch[..n], |src| machine.render(src))?;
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
    #[cfg(feature = "pi4-jit")]
    last_gap: u64,
    pub gaps: u32,
    pub notes: u32,
    pub dropped: u32,
    pub block: usize,
}

impl Stream {
    pub fn start(
        fw: Arc<[u8]>,
        warmup: Warmup,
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
                    let queues = WorkerQueues {
                        events: rx,
                        audio: tx,
                        actions: ui,
                    };
                    worker(&fw, warmup, rate, &state, queues, sink)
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
            #[cfg(feature = "pi4-jit")]
            last_gap: 0,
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
        #[cfg(feature = "pi4-jit")]
        {
            self.last_gap = 0;
        }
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

    pub fn process(
        &mut self,
        output: &mut [Stereo],
        midi: &[MidiEventV1],
        lead: u8,
        two_blocks: bool,
    ) {
        self.block = output.len();
        let target = queue_target(self.rate, self.block, lead, two_blocks);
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
        #[cfg(feature = "pi4-jit")]
        if self.refilling && !discarded && self.shared.ready.load(Acquire) != self.epoch {
            // Only the consumer can drain this epoch. No early start
            // during initial warmup or a reset. Keep the producer target
            // and MIDI scheduling unchanged.
            let resume = recovery_frames(target, self.block, self.taken - self.last_gap, self.rate);
            if self.audio.slots() >= resume {
                self.shared.ready.store(self.epoch, Release);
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
        #[cfg(feature = "pi4-jit")]
        if self.refilling {
            self.last_gap = self.taken;
        }
        let available = self.audio.slots().min(output.len());
        // Publish one read index per block. The producer can refill while
        // the callback measures the onset in the host-owned output buffer.
        if let Ok(chunk) = self.audio.read_chunk(available) {
            let (left, right) = chunk.as_slices();
            for (dst, (_, frame)) in output.iter_mut().zip(left.iter().chain(right)) {
                *dst = finish(*frame, self.rate);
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
    fn windows_queue_reserve_tracks_host_blocks_and_rate() {
        assert_eq!(queue_target(48000, 128, 16, true), 768);
        assert_eq!(queue_target(48000, 256, 20, true), 960);
        assert_eq!(queue_target(48000, 480, 16, true), 960);
        assert_eq!(queue_target(48000, 512, 16, true), 1056);
        assert_eq!(queue_target(44100, 512, 16, true), 1058);
        assert_eq!(queue_target(48000, 512, 32, true), 1536);
        assert_eq!(queue_target(48000, 512, 16, false), 768);
        assert_eq!(queue_target(48000, 2048, 16, true), 2048);
        assert_eq!(queue_target(48000, 2048, 16, false), 2048);
    }
    #[cfg(feature = "pi4-jit")]
    #[test]
    fn recovery_preserves_startup_and_repeated_gap_reserve() {
        assert_eq!(recovery_frames(1344, 256, 0, 48000), 1344);
        assert_eq!(recovery_frames(1344, 256, 11999, 48000), 1344);
        assert_eq!(recovery_frames(1344, 256, 12000, 48000), 672);
        assert_eq!(recovery_frames(1344, 480, 12000, 48000), 960);
        assert_eq!(recovery_frames(256, 256, 12000, 48000), 256);
    }

    #[cfg(feature = "pi4-jit")]
    #[test]
    fn callback_recovers_once_then_waits_for_full_queue_and_respects_reset() {
        // Drive both ends by hand so a worker cannot hide an underrun.
        let (mut tx, audio) = RingBuffer::new(2048);
        let (events, mut rx) = RingBuffer::new(8);
        let (actions, _ui) = RingBuffer::new(8);
        let mut stream = Stream {
            shared: Arc::new(Shared {
                stop: false.into(),
                epoch: 1.into(),
                target: 960.into(),
                clock: 55.into(),
                master: 900.into(),
                misses: 0.into(),
                ready: 1.into(),
                progress: 100.into(),
                failed: false.into(),
            }),
            thread: None,
            events,
            actions,
            audio,
            rate: 48000,
            epoch: 1,
            taken: 12000,
            last_due: 0,
            probe: Probe::default(),
            refilling: false,
            last_gap: 0,
            gaps: 0,
            notes: 0,
            dropped: 0,
            block: 0,
        };
        let mut feed = |n, epoch| {
            for _ in 0..n {
                assert!(
                    tx.push((
                        epoch,
                        Interpolation {
                            pair: [[16384; 2]; 2],
                            phase: 0
                        }
                    ))
                    .is_ok()
                );
            }
        };
        let mut out = [[0.; 2]; 240];
        feed(40, 1);
        stream.process(&mut out, &[], 20, false);
        assert_eq!((out[39], out[40], stream.gaps), ([0.5; 2], [0.; 2], 1));
        feed(480, 1);
        let note = MidiEventV1 {
            frame: 3,
            length: 3,
            data: [0x90, 60, 100],
        };
        stream.process(&mut out, &[note], 20, false);
        assert_eq!(out, [[0.5; 2]; 240]);
        assert_eq!(rx.pop().unwrap().at, 12040 + 960 + 3);
        stream.process(&mut out, &[], 20, false);
        stream.process(&mut out, &[], 20, false);
        feed(480, 1);
        stream.process(&mut out, &[], 20, false);
        assert_eq!(
            (out[0], stream.gaps, stream.audio.slots()),
            ([0.; 2], 3, 480)
        );
        feed(480, 1);
        stream.process(&mut out, &[], 20, false);
        assert_eq!(out, [[0.5; 2]; 240]);
        stream.reset();
        feed(480, 2);
        stream.process(&mut out, &[], 20, false);
        assert_eq!(
            (out[0], stream.taken, stream.audio.slots()),
            ([0.; 2], 0, 480)
        );
        assert_eq!(stream.meter(7), 0.);
    }

    #[test]
    fn batches_match_one_frame_at_a_time_without_reading_past_midi() {
        fn sample(i: usize) -> [i16; 2] {
            [(i * 811) as i16, (i * 997) as i16]
        }
        for rate in [22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000] {
            let mut r = Resampler {
                rate,
                phase: 0,
                pair: [sample(0), sample(1)],
            };
            let mut batch = [(9, Payload::default()); BURST];
            let mut cursor = 2;
            let mut phase = 0;
            let mut next = 2;
            for n in [1, 0, 63, 4, 9, BURST, 2, 1, 48]
                .into_iter()
                .cycle()
                .take(200)
            {
                r.render(&mut batch[..n], |src| {
                    for dst in src {
                        *dst = sample(cursor);
                        cursor += 1;
                    }
                    Ok(())
                })
                .unwrap();
                for &(epoch, frame) in &batch[..n] {
                    assert_eq!(epoch, 9);
                    while phase >= rate {
                        phase -= rate;
                        next += 1;
                    }
                    let t = phase as f32 / rate as f32;
                    phase += RATE as u32;
                    let expected = std::array::from_fn(|ch| {
                        let a = sample(next - 2)[ch] as f32;
                        (a + t * (sample(next - 1)[ch] as f32 - a)) / 32768.
                    });
                    assert_eq!(finish(frame, rate), expected);
                }
                assert_eq!((cursor, r.phase), (next, phase));
            }
        }
    }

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
