//! Only the emulator accesses the machine. The publisher sees owned snapshots.
use rackforge_plugin_api::abi::PublishPanelFnV1;
use rf_fm1_engine::Engine;
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    ffi::c_void,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy)]
pub struct Sink {
    pub context: *mut c_void,
    pub publish: PublishPanelFnV1,
}
// SAFETY: the panel ABI explicitly permits the worker to use the host context
// until destroy. Stream::drop joins it before letting the host reclaim it.
unsafe impl Send for Sink {}

// Exactly one LCD buffer crosses the two SPSC queues. If compression or
// the host stalls, skip a visual update without waiting on the synth.
struct Snapshot {
    lcd: Vec<u16>,
    leds: [u8; 41],
    notes: u32,
}

struct Publisher {
    available: Consumer<Snapshot>,
    filled: Producer<Snapshot>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Publisher {
    fn start(sink: Sink) -> std::io::Result<Self> {
        let (filled, mut pending) = RingBuffer::<Snapshot>::new(1);
        let (mut recycle, available) = RingBuffer::new(1);
        let stop = Arc::new(AtomicBool::new(false));
        let closed = stop.clone();
        let handle = thread::Builder::new()
            .name("RF-FM1 panel".into())
            .spawn(move || {
                let mut bytes = Vec::with_capacity(49 + 240 * 240 * 2);
                let mut idle = Some(Snapshot {
                    lcd: vec![0; 240 * 240],
                    leds: [0; 41],
                    notes: 0,
                });
                while !closed.load(Ordering::Acquire) {
                    if let Ok(frame) = pending.pop() {
                        encode(&mut bytes, &frame.leds, frame.notes, &frame.lcd);
                        sink.send(&bytes);
                        idle = Some(frame);
                    }
                    if idle.is_some() && sink.wanted() {
                        let frame = idle.take().unwrap();
                        if recycle.push(frame).is_err() {
                            break;
                        }
                    }
                    if !closed.load(Ordering::Acquire) {
                        thread::park();
                    }
                }
            })?;
        Ok(Self {
            available,
            filled,
            stop,
            thread: Some(handle),
        })
    }

    fn capture(&mut self, machine: &mut Engine, notes: u32) {
        if let Ok(mut frame) = self.available.pop() {
            frame.leds = machine.panel_leds();
            frame.notes = notes;
            frame.lcd.copy_from_slice(machine.display_rgb565());
            // Only one frame exists. It cannot also be waiting in filled.
            let _ = self.filled.push(frame);
        }
        if let Some(handle) = &self.thread {
            handle.thread().unpark();
        }
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            handle.thread().unpark();
            let _ = handle.join();
        }
    }
}

impl Sink {
    fn wanted(&self) -> bool {
        // SAFETY: the publisher is joined before the host context expires.
        unsafe { (self.publish)(self.context, std::ptr::null(), 0) }
    }

    fn send(&self, bytes: &[u8]) {
        // SAFETY: bytes remain valid for the host's synchronous copy.
        unsafe { (self.publish)(self.context, bytes.as_ptr(), bytes.len()) };
    }
}

pub struct Action {
    pub at: u64,
    pub epoch: u32,
    pub index: u32,
    pub value: u16,
    pub velocity: u8,
}

#[derive(Default)]
pub struct Panel {
    publisher: Option<Publisher>,
    notes: u32,
    last_poll: u64,
    // A press and release may arrive during one host callback. Let the
    // firmware scan a contact before releasing it, even for very short taps.
    held_until: [u64; 27],
    buttons_until: [u64; 14],
    pending: u64,
}

impl Panel {
    pub fn new(sink: Option<Sink>) -> std::io::Result<Self> {
        Ok(Self {
            publisher: sink.map(Publisher::start).transpose()?,
            ..Self::default()
        })
    }

    pub fn reset(&mut self) {
        *self = Self {
            publisher: self.publisher.take(),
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
        let Some(publisher) = &mut self.publisher else {
            return;
        };
        if now - self.last_poll < u64::from(rate) / 30 {
            return;
        }
        self.last_poll = now;
        publisher.capture(machine, self.notes);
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
fn encode(buf: &mut Vec<u8>, leds: &[u8; 41], notes: u32, lcd: &[u16]) {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocked_host_keeps_one_snapshot_and_never_calls_from_render_thread() {
        use std::{sync::mpsc, time::Duration};
        struct Host {
            delivered: mpsc::Sender<(thread::ThreadId, u32)>,
            resume: mpsc::Receiver<()>,
        }
        unsafe extern "C" fn publish(ctx: *mut c_void, data: *const u8, len: usize) -> bool {
            if data.is_null() {
                return true;
            }
            if len < 49 {
                return false;
            }
            // SAFETY: the host outlives the worker and the packet is valid during publish.
            let host = unsafe { &*ctx.cast::<Host>() };
            let notes = unsafe { data.add(45).cast::<u32>().read_unaligned() };
            let _ = host
                .delivered
                .send((thread::current().id(), u32::from_le(notes)));
            host.resume.recv_timeout(Duration::from_secs(3)).is_ok()
        }
        let (delivered, rx) = mpsc::channel();
        let (tx, resume) = mpsc::channel();
        let mut host = Host { delivered, resume };
        let mut worker = Publisher::start(Sink {
            context: (&raw mut host).cast(),
            publish,
        })
        .unwrap();
        for notes in [1, 2] {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            let mut frame = loop {
                if let Ok(frame) = worker.available.pop() {
                    break frame;
                }
                assert!(std::time::Instant::now() < deadline);
                thread::sleep(Duration::from_millis(1));
            };
            frame.notes = notes;
            assert!(worker.filled.push(frame).is_ok());
            worker.thread.as_ref().unwrap().thread().unpark();
            let (id, mask) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_ne!(thread::current().id(), id);
            assert_eq!(mask, notes);
            assert!(worker.available.pop().is_err());
            tx.send(()).unwrap();
        }
        drop(worker);
    }

    #[test]
    fn packet_size_and_fallback() {
        let mut v = Vec::new();
        encode(&mut v, &[0; 41], 5, &vec![0xf800; 57600]);
        assert_eq!(v.len(), 53);
        assert_eq!(&v[43..], &[0, 0, 5, 0, 0, 0, 0, 225, 0, 248]);
        encode(&mut v, &[0; 41], 0, &(0..57600).collect::<Vec<_>>());
        assert_eq!((v[1], v.len()), (0, 115249));
        assert!(v.len() <= rackforge_plugin_api::abi::MAX_PANEL_BYTES);
    }
}
