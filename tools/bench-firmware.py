"""Compare local FM-1 firmware on Windows x64 or Linux ARM64 using the plugin ABI."""
import argparse
import ctypes as c
import hashlib
import json
import statistics
import sys
import time
from pathlib import Path

from latency import Api, B, Block, D, Event, Host, P, Resource, Z, check

RATE = 48000
PANEL = c.CFUNCTYPE(c.c_bool, P, P, Z)


def worker_seconds():
    # Exclude the paced test host (including its PCM analysis).
    return time.process_time() - time.thread_time()


def worker_snapshot():
    """Linux CPU runtime in ns and last processor, indexed by kernel TID."""
    snapshot = {}
    for task in Path('/proc/self/task').iterdir():
        try:
            name = (task / 'comm').read_text().strip()
            if not name.startswith('RF-FM1'):
                continue
            # The thread name in stat may contain spaces or parentheses.
            fields = (task / 'stat').read_text().rsplit(')', 1)[1].split()
            runtime = int((task / 'schedstat').read_text().split()[0])
            snapshot[task.name] = (name, runtime, int(fields[39 - 3]))
        except (FileNotFoundError, ProcessLookupError):
            continue
    return snapshot


def worker_usage(before, after):
    # Endpoint CPU IDs are samples. Linux can migrate a thread in between.
    rows = []
    for tid, (name, end, last) in after.items():
        _, start, first = before.get(tid, (name, 0, None))
        rows.append(dict(name=name, pre_cpu_ms=round(start / 1e6, 2),
                         stress_cpu_ms=round((end - start) / 1e6, 2),
                         start_core=first, end_core=last))
    return rows


def temperature():
    sensor = Path('/sys/class/thermal/thermal_zone0/temp')
    return round(int(sensor.read_text()) / 1000, 1) if sensor.exists() else None


def run(dll, args, item):
    factory = item['name'] == 'Felucca'
    drums = item['name'] == 'X0X'
    folder = args.package / 'firmware' if factory else args.files
    path = (folder / item['file']).resolve()
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != item['sha256']:
        raise ValueError(f'Bad hash for {path}')
    fw = str(path).encode()

    @Resource
    def resource(ctx, key, n, dest, capacity):
        if c.string_at(key, n) != (b'felucca' if factory else b'firmware'):
            return 0
        if dest:
            c.memmove(dest, fw, min(capacity, len(fw)))
        return len(fw)

    screens = 0

    @PANEL
    def publish(ctx, data, size):
        nonlocal screens
        if data:
            c.string_at(data, size)
            screens += 1
        return True

    api = dll.rackforge_plugin_entry_v1().contents
    host = Host(c.sizeof(Host), 0x1000c, None, None, resource)
    instance = api.create(c.byref(host))
    if not instance:
        raise RuntimeError('Failed to create instance')

    def get(index):
        out = D()
        check(api.get(instance, index, c.byref(out)))
        return out.value

    def set_value(index, value):
        check(api.set(instance, index, value))

    try:
        expected = 0 if factory else max(2, int.from_bytes(bytes.fromhex(digest)[:4], 'little'))
        if get(78) != expected:
            raise RuntimeError('Unexpected firmware or fallback')
        frames = args.block
        step = frames / RATE
        if not args.no_panel:
            dll.rackforge_plugin_connect_panel_v1(instance, None, publish)
        if args.lead is not None or not args.defaults:
            set_value(0, args.lead or 20)
        if args.mhz is not None or not args.defaults:
            set_value(10, args.mhz or 45)
        pcm = (c.c_float * (frames * 2))()
        batch = (Event * 5)()
        block = Block(c.sizeof(Block), frames, 0, 2, None, c.addressof(pcm), c.addressof(batch))
        ptr = c.byref(block)
        # Python 3.12 on Windows uses GetTickCount64 for monotonic()
        # (15.625 ms here). Use QPC for both deadlines and measurements.
        start = time.perf_counter()
        check(api.activate(instance, RATE, frames, 0, 2))
        while get(7) != 1:
            if time.perf_counter() - start > 40 or get(7) == 2:
                raise RuntimeError(f'Failed to prime at {get(77)}%')
            check(api.process(instance, ptr))
            time.sleep(step)
        ready = time.perf_counter()
        period = round(args.interval / step)
        beat = round(args.chord_ms / 1000 / step)
        voicing = (0, 4, 7, 12)[:args.voices]
        first = round(.35 / step)
        stress = round(args.stress / step)
        pre = round(1.8 / step) if drums else period * args.notes
        onsets, calls, late = [], [], []
        short_runs = []
        gap_blocks = []
        consecutive = 0
        previous_gaps = int(get(3))
        pending = transport = None
        pcm_hash = hashlib.sha256() if args.pcm_hash else None
        background = peak = 0.
        for i in range(pre + stress):
            block.count = 0
            k = i - pre
            offset = i % period
            if k >= 0 and not drums:
                if not args.no_bend:
                    batch[0] = Event(0, 3, (B * 3)(0xe0, k % 128, 48 + k % 32))
                    block.count = 1
                if k % beat in (0, beat - 2):
                    on = k % beat == 0
                    for j, pitch in enumerate(voicing):
                        key = 48 + (k // beat) % 12 + pitch
                        batch[block.count + j] = Event(0, 3, (B * 3)(0x90 if on else 0x80, key, 100 if on else 0))
                    block.count += len(voicing)
            elif not drums and offset in (first, first + round(.18 / step)):
                on = offset == first
                batch[0] = Event(frames // 3, 3, (B * 3)(0x90 if on else 0x80, 60, 100 if on else 0))
                block.count = 1
                if on:
                    pending = (i * frames + frames // 3, get(2), get(3))
            due = ready + i * step
            delay = due - time.perf_counter()
            if delay > 0:
                time.sleep(delay)
            if drums:
                # X0X starts on an empty 909 pattern. Enter a kick, then PLAY.
                for index, edge in [(28, first), (26, round(1 / step))]:
                    if i in (edge, edge + round(.12 / step)):
                        set_value(index, int(i == edge))
                        if index == 26 and i == edge:
                            pending = (i * frames, 0, get(3))
            if k == 0:
                if args.thread_stats:
                    workers = worker_snapshot()
                cpu_start = worker_seconds()
                wall_start = time.perf_counter()
                gaps_pre, dma_pre, screens_pre = int(get(3)), int(get(11)), screens
            t = time.perf_counter()
            check(api.process(instance, ptr))
            calls.append((time.perf_counter() - t) * 1e6)
            late.append((t - due) * 1000)
            if get(7) == 2:
                raise RuntimeError('Worker stopped')
            if args.gap_stats:
                gaps_now = int(get(3))
                if gaps_now > previous_gaps:
                    if len(gap_blocks) < 20:
                        gap_blocks.append(i)
                    consecutive += 1
                elif consecutive:
                    short_runs.append(consecutive)
                    consecutive = 0
                previous_gaps = gaps_now
            if pcm_hash is not None:
                pcm_hash.update(pcm)
            if i < first:
                background = max(background, max(map(abs, pcm)))
            if k >= 0:
                peak = max(peak, max(map(abs, pcm)))
            if pending is not None:
                origin, before, gaps = pending
                for j, sample in enumerate(pcm):
                    index = i * frames + j // 2
                    if index >= origin and abs(sample) >= .001:
                        ms = 1000 * (index - origin) / RATE
                        if get(3) == gaps and ms < 500:
                            if drums:
                                transport = round(ms, 2)
                            elif get(2) > before:
                                if abs(ms - get(1)) > .00001:
                                    raise RuntimeError('Meter and PCM disagree')
                                onsets.append(round(ms, 3))
                        pending = None
                        break
                if (i + 1) * frames - origin > RATE // 2:
                    pending = None
        wall = time.perf_counter() - wall_start
        cpu = worker_seconds() - cpu_start
        details = {}
        if not drums and (args.chord_ms != 240 or args.voices != 4):
            details.update(voices=args.voices, chord_ms=round(beat * step * 1000, 2))
        if args.no_bend and not drums:
            details['pitch_bend'] = False
        if args.gap_stats:
            if consecutive:
                short_runs.append(consecutive)
            # Include the partially filled callback. These durations bound
            # the affected host time, including audio that did make it out.
            details.update(gap_runs=len(short_runs), first_gap_blocks=gap_blocks,
                           max_run_ms=round(max(short_runs, default=0) * step * 1000, 2),
                           mean_run_ms=round(statistics.mean(short_runs) * step * 1000, 2)
                           if short_runs else 0)
        if args.thread_stats:
            details["workers"] = worker_usage(workers, worker_snapshot())
        return dict(**details, name=item['name'], version=item['version'], block=frames, lead=get(9),
                    mhz=int(get(10)), stress=args.stress, notes=0 if drums else args.notes,
                    interval=args.interval, boot_s=round(ready-start, 2),
                    onset_ms=onsets, median_ms=round(statistics.median(onsets), 2) if onsets else None,
                    play_ms=transport, cpu_pct=round(100 * cpu / wall, 1), panel_frames=screens-screens_pre,
                    gaps=int(get(3)), gaps_pre=gaps_pre, dma=int(get(11)), dma_pre=dma_pre,
                    dropped=int(get(8)), events=int(get(4)), peak=round(peak, 5),
                    baseline=round(background, 5), callback_p99_us=round(sorted(calls)[int(.99*len(calls))], 1),
                    late_ms=round(max(late), 2), temp_c=temperature(),
                    pcm_sha256=pcm_hash.hexdigest() if pcm_hash is not None else None)
    finally:
        api.deactivate(instance)
        api.destroy(instance)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--package', type=Path, default=Path('unpacked'))
    parser.add_argument('--files', type=Path, default=Path('.'))
    parser.add_argument('--defaults', action='store_true', default=sys.platform == 'win32',
                        help='Keep firmware-specific plugin defaults (automatic on Windows)')
    parser.add_argument('--lead', type=int, choices=range(6, 49), metavar='MS', help='Override queue length (Linux baseline 20)')
    parser.add_argument('--mhz', type=int, choices=range(40, 241), metavar='MHZ', help='Override emulated clock (Linux baseline 45)')
    parser.add_argument('--block', type=int, choices=[128, 256, 480, 512], default=128)
    parser.add_argument('--notes', type=int, default=3)
    parser.add_argument('--interval', type=float, default=1.8)
    parser.add_argument('--stress', type=int, default=8)
    parser.add_argument('--pcm-hash', action='store_true', help='Hash post-ready stereo PCM for regression tests')
    parser.add_argument('--gap-stats', action='store_true',
                        help='Group consecutive incomplete callbacks and report their duration')
    parser.add_argument('--chord-ms', type=int, default=240, metavar='MS',
                        help='Time between attacks, rounded to whole blocks (minimum 50 ms)')
    parser.add_argument('--voices', type=int, default=4, choices=(1, 2, 3, 4),
                        help='Simultaneous notes per attack in the stress section')
    parser.add_argument('--no-bend', action='store_true',
                        help='Play the same chords without continuous pitch bend')
    parser.add_argument('--no-panel', action='store_true')
    parser.add_argument('--thread-stats', action='store_true',
                        help='Sample Linux worker CPU time and core IDs at stress boundaries')
    parser.add_argument('--require-clean', action='store_true',
                        help='Fail after all runs on missing signal, incomplete blocks, DMA warnings or MIDI drops')
    parser.add_argument('names', nargs='*')
    args = parser.parse_args()
    if args.chord_ms < 50:
        parser.error('The chord interval must leave room for the release')
    if args.notes < 0 or args.stress < 1 or args.interval < 1:
        parser.error('Invalid duration')
    if args.thread_stats and not sys.platform.startswith('linux'):
        parser.error('--thread-stats requires Linux /proc')
    binary = 'rf_fm1_plugin.dll' if sys.platform == 'win32' else 'librf_fm1_plugin.so'
    lib = c.CDLL(str((args.package / 'lib' / binary).resolve()))
    lib.rackforge_plugin_entry_v1.restype = c.POINTER(Api)
    lib.rackforge_plugin_connect_panel_v1.argtypes = [P, P, PANEL]
    lib.rackforge_plugin_connect_panel_v1.restype = None
    catalog = json.loads((args.package / 'web/community.json').read_text())['firmwares']
    entries = {entry['name']: entry for entry in catalog}
    unknown = set(args.names) - entries.keys()
    if unknown:
        parser.error(f'Unknown firmware {sorted(unknown)}. Choose from {list(entries)}')
    failed = []
    for name in args.names or list(entries):
        result = run(lib, args, entries[name])
        print(json.dumps(result), flush=True)
        if args.require_clean and (not result['peak'] or result['gaps'] or result['dma'] or result['dropped']):
            failed.append(name)
    if failed:
        raise SystemExit(f"Playback check failed for {', '.join(failed)}")
