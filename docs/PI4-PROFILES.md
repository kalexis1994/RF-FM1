# RF-FM1 0.3.4 on Raspberry Pi 4B

Measured 16 December 2026. Same Pi 4B Rev 1.4, 1.8 GHz and 48 kHz
[ABI probe and methodology](PI4-FIRMWARE.md) as the 0.3.3 baseline.
RackForge Core continued running separately. These runs used the shared
library extracted from the Linux AArch64 archive, with continuous panel
demand, three or four single notes followed by four-note chords every
240 ms and pitch bend every block. X0X instead plays a programmed kick.
The first build below used a 32 ms queue for FMini-1. The final build
changes only that firmware's initial queue to 40 ms. The Linux library
differs by one byte. Archive SHA-256
`87c564c17f1d2e0f9a1cc2b71be399880fef37b7873d9b6613be28dcfc7e5340`.

| Firmware | Frames | MHz | Queue ms | Ready s | Load s | CPU % | Median onset ms (clean/attempts) | Incomplete blocks |
|---|---:|---:|---:|---:|---:|---:|---|---:|
| Felucca | 256 | 42 | 18 | 4.12 | 40 | 69.3 | 25.35 (4/4) | 0 |
| FMini-1 | 256 | 53 | 32 | 3.69 | 40 | 84.9 | 40.21 (1/4) | 8 |
| X0X | 256 | 55 | 20 | 3.14 | 40 | 63.5 | PLAY 50.98 | 0 |
| Felucca | 128 | 42 | 18 | 4.24 | 20 | 73.2 | 25.88 (3/3) | 0 |
| FMini-1 | 128 | 53 | 32 | 3.72 | 20 | 85.4 | 37.98 (1/3) | 13 |
| X0X | 128 | 55 | 20 | 3.17 | 20 | 63.7 | PLAY 53.65 | 0 |

All six trials had zero pre-load gaps, MIDI drops and virtual DMA warnings.
CPU includes the emulator and panel workers, expressed relative to one core.
The display delivered roughly 30 frames per second. A 128-frame run sends
twice as many bends per second as a 256-frame run. Different test lengths,
MIDI traffic and scheduling make small differences hard to interpret.

Felucca improved from 28.21 ms in the earlier short 128-frame baseline to
25.88 ms here. The clock, startup, queue and code all changed. X0X reports
transport-to-kick time. An additional PLAY check with no programmed steps
produced silence. FMini-1 gave only one measurable attack per run at this
spacing and still lost blocks under sustained load. None of these figures
includes the keyboard, host routing, USB buffering or analog output.

## FMini-1 follow-up

At 53 MHz with a 40 ms queue, 256 frames and notes spaced 2.7 seconds
apart, the first 45-second trial measured 46.62 ms median (3/3), zero
incomplete blocks, zero MIDI drops and zero DMA warnings. The extra space
between single notes allows the tail to decay. It does not change the
stress workload. Repeating those settings with the final archive reproduced
all three attack times but missed 8 of about 8,438 stress blocks. The
worker averaged 83.8% of one CPU. At 128 frames, the final profile produced
a 47.52 ms median (3/3), 32 incomplete blocks across 20 seconds of stress
and 86.8% CPU. Both repeats had zero startup gaps, dropped MIDI or DMA
warnings. Treat this profile as experimental.

## Other checks

The Windows ABI probe at 48 kHz, 480 frames, 240 MHz and 16 ms measured
23.85 ms median across three notes and six seconds of stress, with zero
gaps, DMA warnings or dropped MIDI. The separate Python panel check verified
the LCD, key, master and preset changes. It did report incomplete audio
blocks while operating the controls on both versions (58 on 0.3.3 and
51 on 0.3.4 in one paired run). The Pi trials above exercise the LCD,
MIDI and X0X transport, without repeated preset switches.

## Where parallelism helps

The emulator runs guest CPUs in order because CPU1 advances against CPU0's
clock, sharing RAM, peripherals, interrupts and locks. In the lab melody
at 45 MHz, the guest instruction deltas over four seconds were as follows.

| Firmware | CPU0 | CPU1 |
|---|---:|---:|
| Felucca | 177,740,000 | 0 |
| FMini-1 | 117,440,000 | 0 |
| SLOOP | 176,560,000 | 6,256,358 |
| JIANT FM | 177,240,000 | 8,809,379 |
| X0X | 175,760,000 | 1,238,925 |

Instruction counts describe this score, not CPU time. The host callback,
emulator and panel publisher can run concurrently. The publisher takes
one reusable LCD snapshot from the producer and returns it after publishing.
If it falls behind the synth skips a visual update. There is no core pinning
or host scheduler change. The upstream JIT and guest scheduling remain intact.

The resampler fetches one batch through the last source frame required
before a queued event. Unit tests compare it with scalar interpolation at
seven sample rates. With AMB-1 on the unchanged profile, both versions
produced the same post-ready float PCM SHA-256
`83908226ae54abe2848de3a7c6c6ec07f6a7baac78d71d9b113436fe1575cae4`.
Both also counted 584 virtual DMA warnings. This checks equivalence on one
input, without qualifying AMB-1 for live use.

## Reproduce

Follow the [file staging steps](PI4-FIRMWARE.md) and use the current
benchmark. The flag `--defaults` preserves the plugin's initial settings.
Without it the historical 20 ms / 45 MHz baseline still applies. Explicit
`--mhz` and `--lead` override either mode.

~~~sh
python3 bench-firmware.py --defaults --block 256 --notes 4 --stress 40 Felucca X0X
python3 bench-firmware.py --defaults --block 256 --notes 4 --stress 40 --lead 32 FMini-1
python3 bench-firmware.py --defaults --block 128 --notes 3 --stress 20 Felucca X0X
python3 bench-firmware.py --defaults --block 128 --notes 3 --stress 20 --lead 32 FMini-1
python3 bench-firmware.py --defaults --block 256 --interval 2.7 --notes 3 --stress 45 FMini-1
python3 bench-firmware.py --defaults --block 128 --interval 2.7 --notes 3 --stress 20 FMini-1
python3 bench-firmware.py --block 256 --lead 30 --notes 1 --stress 2 --pcm-hash AMB-1
./rf-fm1-lab unpacked/firmware/felucca-1.8.5.fwsc felucca.wav 128 1 jit 45
~~~
