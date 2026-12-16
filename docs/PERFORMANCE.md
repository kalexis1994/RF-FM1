# Offline performance baseline

Following RF-5's approach, keep a repeatable reference render and check
sample equality before assessing faster execution. Each RF-5 worker owns one
independent voice. FM-1 firmware controls its own voice allocation and both
virtual CPU cores share memory, timers and peripherals. For now one engine
owns the entire machine, including its DMA queue and LCD.

## Workload

Run `./tools/check-felucca.ps1 -CompareInterpreter` on Windows. The package
is Felucca 1.8.5 (FM-1_918). The default emulated clock is 240 MHz. Discard
two seconds of stereo audio after boot and schedule seven notes on DIN
channel 1. Timings are relative to the virtual clock at the end of warmup.
There can still be audio pending from the previous DMA burst. Render four
seconds of audio without pacing. Disk writes and hashing happen afterwards.
The timing includes scheduling delays on the host OS. Percentiles and
over-budget counts cover full blocks only.

## Example run on 2026-12-16

Windows x86-64, Ryzen 5 5600X, Rust 1.98.0 release, 44,100 frames/s.

| Mode | Frames | Input | Speed | p99 ms | Max ms | Blocks over budget |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| JIT | 128 | MIDI | 1.83x | 2.663 | 9.006 | 6 / 1378 |
| JIT | 257 | MIDI | 1.70x | 6.047 | 10.348 | 8 / 686 |
| JIT | 128 | None | 1.84x | 2.491 | 2.912 | 1 / 1378 |
| Interpreter | 128 | MIDI | 0.36x | 12.088 | 16.933 | 1346 / 1378 |

All three MIDI renders had identical PCM, peak 7053. The input-free pass was
silent. The script checks SHA-256 over little-endian interleaved stereo PCM.
This establishes agreement on one workload only. It says nothing about
fidelity to the physical hardware or compatibility with other firmwares.

The 128-frame deadline is 2.902 ms. An earlier prototype run achieved only
1.08x and exceeded that deadline in 503 of 1378 blocks. Machine load and
build differences were uncontrolled. A single timing pass cannot predict
live stability. No audio device was opened and no XRUNs were measured.

## Live measurements

The worker now uses a bounded queue with a nonblocking callback. See
[Live audio](LIVE.md) for the Raspberry Pi 4B runs and how to repeat them.
