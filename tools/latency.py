"""Paced RackForge native ABI probe. No audio device or MIDI hardware required."""
import argparse
import ctypes as c
import statistics
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
U, B, P, Z, D = c.c_uint32, c.c_uint8, c.c_void_p, c.c_size_t, c.c_double
Resource = c.CFUNCTYPE(Z, P, P, Z, P, Z)


class Host(c.Structure):
    _fields_ = [('size', U), ('version', U), ('context', P), ('log', P),
                ('resource', Resource), ('data', P), ('publish', P)]


class Event(c.Structure):
    _fields_ = [('frame', U), ('length', B), ('data', B * 3)]


class Block(c.Structure):
    _fields_ = [('size', U), ('frames', U), ('inputs', U), ('outputs', U),
                ('src', P), ('dst', P), ('midi', P), ('count', U),
                ('parameters', P), ('n_params', U), ('wide', P), ('n_wide', U)]


class Api(c.Structure):
    _fields_ = [('size', U), ('version', U), ('descriptor', P), ('schema', P),
                ('catalog', P), ('create', c.CFUNCTYPE(P, P)), ('destroy', c.CFUNCTYPE(None, P)),
                ('activate', c.CFUNCTYPE(c.c_int, P, D, U, U, U)),
                ('deactivate', c.CFUNCTYPE(c.c_int, P)), ('reset', P),
                ('set', c.CFUNCTYPE(c.c_int, P, U, D)),
                ('get', c.CFUNCTYPE(c.c_int, P, U, c.POINTER(D))),
                ('save', P), ('load', P), ('preset', P),
                ('process', c.CFUNCTYPE(c.c_int, P, P))]


@Resource
def resource(ctx, key, n, dest, capacity):
    if c.string_at(key, n) != b'felucca':
        return 0
    path = str(args.firmware.resolve()).encode()
    if dest:
        c.memmove(dest, path, min(capacity, len(path)))
    return len(path)


def check(status):
    if status:
        raise RuntimeError(f'RackForge ABI error {status}')


def probe(api, args):
    rate, frames = args.rate, args.block
    host = Host(c.sizeof(Host), 0x1000c, None, None, resource)
    handle = api.create(c.byref(host))
    if not handle:
        raise RuntimeError('Could not load Felucca 1.8.5')

    def get(index):
        value = D()
        check(api.get(handle, index, c.byref(value)))
        return value.value

    try:
        if args.lead:
            check(api.set(handle, 0, args.lead))
        if args.mhz:
            check(api.set(handle, 10, args.mhz))
        check(api.activate(handle, rate, frames, 0, 2))
        data = (c.c_float * (2 * frames))()
        block = Block(c.sizeof(Block), frames, 0, 2, None, c.addressof(data))
        timeout = time.monotonic() + 30
        while get(7) != 1:
            if get(7) == 2 or time.monotonic() >= timeout:
                raise RuntimeError('Worker failed to prime')
            check(api.process(handle, c.byref(block)))
            time.sleep(0.005)
        period = round(rate * 2.7 / frames)
        stress_blocks = round(rate * args.stress / frames)
        # Four-note chords, frequent changes and pitch wheel traffic.
        beat = max(4, round(0.24 * rate / frames))
        batch = (Event * 5)()
        peak = 0.
        gaps = []
        jitter = []
        measurements, calls = [], []
        pending = None
        before = 0
        start = time.perf_counter()
        for i in range(period * args.notes + stress_blocks):
            offset = i % period
            note = 60
            block.count = 0
            k = i - period * args.notes
            if k >= 0:
                phase = k % beat
                batch[0] = Event(0, 3, (B * 3)(0xe0, k % 128, 48 + (k % 32)))
                block.midi, block.count = c.addressof(batch), 1
                if phase in (0, beat - 2):
                    for j, semitone in enumerate((0, 4, 7, 12)):
                        key = 48 + (k // beat) % 12 + semitone
                        batch[j+1] = Event(0, 3, (B * 3)(0x90 if phase == 0 else 0x80, key, 100 if phase == 0 else 0))
                    block.count = 5
            elif offset in (period // 8, period // 5):
                on = offset == period // 8
                event = Event(frames // 3, 3, (B * 3)(0x93 if on else 0x83, note, 100 if on else 0))
                block.midi, block.count = c.addressof(event), 1
                if on:
                    pending = i * frames + event.frame
            due = start + i * frames / rate
            time.sleep(max(0, due - time.perf_counter()))
            t = time.perf_counter()
            check(api.process(handle, c.byref(block)))
            calls.append((time.perf_counter() - t) * 1e6)
            jitter.append((t-due)*1e3)
            if get(3) > len(gaps):
                gaps.append(round(i*frames/rate, 3))
            if k >= 0 and k % 8 == 0:
                peak = max(peak, max(map(abs, data)))
            if get(7) == 2:
                raise RuntimeError('Worker halted')
            if pending is not None:
                for j, sample in enumerate(data):
                    if abs(sample) >= 0.001:
                        measured = 1000 * (i * frames + j // 2 - pending) / rate
                        if get(2) > before:
                            if abs(measured - get(1)) > 0.00001:
                                raise RuntimeError('Meter disagrees with the output PCM')
                            measurements.append(measured)
                            before = get(2)
                        pending = None
                        break
        print(f'{rate} Hz, {frames} frames, target {get(9):.2f} ms, '
              f'{len(measurements)}/{args.notes} clean attacks, '
              f'{int(get(3))} starved blocks, {int(get(8))} dropped MIDI events')
        print(f'Clock {get(10):.0f} MHz, firmware DMA misses {get(11):.0f}, '
              f'notes {get(4):.0f}, stress peak {peak:.4f}, host max late {max(jitter):.2f} ms')
        if gaps:
            print('First starved blocks (s)',gaps[:12])
        if stress_blocks and peak < .001:
            raise RuntimeError('Silent stress render')
        if not measurements and args.notes:
            raise RuntimeError('No isolated onset captured')
        if measurements:
            print(f'Onset ms min {min(measurements):.2f} median {statistics.median(measurements):.2f} '
              f'max {max(measurements):.2f}, callback p99 {sorted(calls)[int(.99*len(calls))]:.1f} us')
        if len(measurements) != args.notes or get(3) or get(8) or get(11):
            raise RuntimeError('Incomplete or interrupted run')
    finally:
        api.deactivate(handle)
        api.destroy(handle)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--rate', type=int, choices=[44100, 48000, 96000], default=48000)
    parser.add_argument('--block', type=int, choices=[64, 128, 256, 480, 512, 1024], default=256)
    parser.add_argument('--lead', type=int, choices=range(6, 49), help="override plugin default (ms)")
    parser.add_argument('--mhz', type=int, choices=range(40, 241, 5))
    parser.add_argument('--stress', type=int, default=0, help='seconds of chord and pitch bend stress after isolated notes')
    parser.add_argument('--firmware', type=Path, default=ROOT / 'firmware/felucca-1.8.5.fwsc')
    parser.add_argument('--notes', type=int, default=6)
    parser.add_argument('--dll', type=Path, default=ROOT / 'target/release/rf_fm1_plugin.dll')
    args = parser.parse_args()
    if args.notes<0 or args.stress<0 or not (args.notes or args.stress):
        parser.error("request at least one note or a positive stress duration")
    dll = c.CDLL(str(args.dll.resolve()))
    dll.rackforge_plugin_entry_v1.restype = c.POINTER(Api)
    probe(dll.rackforge_plugin_entry_v1().contents, args)
