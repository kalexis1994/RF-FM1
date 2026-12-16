"""Offline native panel test. Uses the real firmware and no device."""
import argparse
import ctypes as c
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
import latency as abi

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--dll', type=Path, default=abi.ROOT / 'target/release/rf_fm1_plugin.dll')
parser.add_argument('--firmware', type=Path, default=abi.ROOT / 'firmware/felucca-1.8.5.fwsc')
parser.add_argument('--snapshot', type=Path)
args = abi.args = parser.parse_args()
publish_type = c.CFUNCTYPE(c.c_bool, abi.P, abi.P, abi.Z)
received = []


@publish_type
def publish(_, data, size):
    if data:
        received.append(c.string_at(data, size))
    return True


def decode(frame):
    assert frame[:1] == b'\1' and len(frame) <= 128 * 1024
    if frame[1] == 1:
        pixels = b''.join(frame[i+2:i+4] * int.from_bytes(frame[i:i+2], 'little')
                          for i in range(49, len(frame), 4))
    else:
        assert frame[1] == 0
        pixels = frame[49:]
    assert len(pixels) == 115200 and len(set(pixels)) > 1
    return pixels


dll = c.CDLL(str(args.dll.resolve()))
dll.rackforge_plugin_entry_v1.restype = c.POINTER(abi.Api)
api = dll.rackforge_plugin_entry_v1().contents
host = abi.Host(c.sizeof(abi.Host), 0x1000c, None, None, abi.resource)
instance = api.create(c.byref(host))
assert instance, 'Felucca could not be loaded'
connect = dll.rackforge_plugin_connect_panel_v1
connect.argtypes = [abi.P, abi.P, publish_type]
connect.restype = None
connect(instance, None, publish)
frames = 480
data = (c.c_float * (2 * frames))()
block = abi.Block(c.sizeof(abi.Block), frames, 0, 2, None, c.addressof(data))


def get(index):
    value = abi.D()
    abi.check(api.get(instance, index, c.byref(value)))
    return value.value


class Parameter(c.Structure):
    _fields_ = [('frame', abi.U), ('index', abi.U), ('value', abi.D)]


def mapped(index, value):
    # MIDI Learn delivers these as parameter events within an audio block.
    event = Parameter(120, index, value)
    block.parameters, block.n_params = c.addressof(event), 1
    try:
        abi.check(api.process(instance, c.byref(block)))
    finally:
        block.parameters, block.n_params = None, 0
    time.sleep(.01)


def render(count):
    peak = 0
    start = time.monotonic()
    for i in range(count):
        abi.check(api.process(instance, c.byref(block)))
        peak = max(peak, max(map(abs, data)))
        assert get(7) != 2
        time.sleep(max(0, start + (i+1) * .01 - time.monotonic()))
    return peak


try:
    abi.check(api.activate(instance, 48000, frames, 0, 2))
    deadline = time.monotonic() + 30
    while get(7) != 1:
        assert time.monotonic() < deadline
        render(1)
    render(35)
    first = received[-1]
    if args.snapshot:
        args.snapshot.write_bytes(first)
    screen = decode(first)
    print('LCD bytes', len(first), 'LEDs', list(first[2:16]))
    mapped(35, 1)  # C4 on the physical matrix
    peak = render(35)
    if args.snapshot:
        args.snapshot.with_suffix('.playing.bin').write_bytes(max(received, key=lambda frame: frame[43]))
    mapped(35, 0)
    render(250)
    tail = render(10)
    assert peak >= .001 and tail < .001, (peak, tail)
    before = decode(received[-1])
    assert all(get(i) == 64 for i in range(70, 77))
    mapped(76, 65)  # Presets, one detent clockwise
    assert get(76) == 65
    render(50)
    after = decode(received[-1])
    assert before != after
    mapped(76, 64)
    render(50)
    assert get(76) == 64 and decode(received[-1]) != after
    for i in range(70, 77):
        for invalid in (-1, 128, .5, float('nan')):
            assert api.set(instance, i, invalid) != 0
        assert get(i) == 64
    mapped(12, 800)
    assert get(12) == 800
    print('Mapped key, Master and Presets verified in both directions')
    print('Frames', len(received), 'C4 peak', peak, 'tail', tail,
          'LCD changed after encoder', before != after, 'starved', get(3))
finally:
    api.deactivate(instance)
    api.destroy(instance)
