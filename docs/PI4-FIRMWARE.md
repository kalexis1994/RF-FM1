# RF-FM1 0.3.3 on Raspberry Pi 4B

Measured 16 December 2026 from commit `887eed0` with the release Cortex-A72 build.
Raspberry Pi 4 Model B Rev 1.4, Linux 6.18.39+rpt-rpi-v8, AArch64, performance
governor at 1.8 GHz. RackForge Core stayed running separately. The probe called
the plugin directly in a temporary directory without opening audio or MIDI devices.
The normal RackForge session, installed plugins and sound settings were left intact.

## How to read the results

- Each run booted one firmware with default sounds. The probe checked its SHA-256
  and active ID. Ready includes the plugin's startup rendering and JIT warmup.
- Stereo PCM at 48 kHz. The baseline uses the configured 128-frame period
  (2.67 ms), 45 MHz emulated clock and 20 ms plugin queue. The panel callback
  requested every available LCD update and copied each packet, with no browser
  rendering. The Python host, OS scheduling and other Core activity affect results.
- For the baseline, three C4 notes at velocity 100, held for 180 ms, spaced
  1.8 s apart. Each clean attack needs 100 ms of prior quiet, then a sample
  at or above −60 dBFS within 500 ms without starvation. The probe checks the
  plugin's meter against stereo output. Reported values already include the
  queue. They exclude keyboard, host routing, device buffering and converters.
  A dash means no qualifying observation. A single attack or an attack from a
  run with dropouts cannot establish reliable latency.
- Load alternates four-note chords every 240 ms, with pitch bend every block.
  X0X uses the first 909 kick step and PLAY instead. Its sequence is a different
  workload and gives no keyboard latency. AMB-1 produced audio before the first
  note, so a silence-based MIDI measurement was unavailable.
- CPU is average worker CPU time during load as a percentage of **one core**,
  estimated as process CPU minus the probe's main thread. It measures time
  actually used, even if the worker supplied too little audio. Gaps count
  partial or empty blocks, not separate audible glitches. DMA is the emulator's
  internal estimate of unrefilled audio halves. This heuristic can also count
  repeating samples. It is independent of the physical audio device.
- “Before” covers startup and isolated notes or transport setup. “Under load”
  shows the increments during the timed stress segment. These are single
  trials on the default patches, not guarantees for other sounds or performances.

## Baseline with the live panel

| Firmware | Version | Frames | MHz | Lead ms | Ready s | Load s | CPU % | Clean attacks ms | Gaps before | Gaps under load | DMA before | DMA under load |
|---|---|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|
| SLOOP | 2.8.5 | 128 | 45 | 20 | 4.6 | 8 | 89.0 | — | 294 | 816 / 3000 | 0 | 0 |
| JIANT FM | V10.9.26 | 128 | 45 | 20 | 6.44 | 8 | 89.1 | — | 835 | 1232 / 3000 | 0 | 0 |
| Skiff | 2.8 | 128 | 45 | 20 | 4.44 | 8 | 89.0 | 27.9 | 36 | 67 / 3000 | 75 | 1337 |
| Felucca | 1.8.5 | 128 | 45 | 20 | 3.48 | 8 | 77.4 | 29.4, 28.2, 27.8 | 0 | 0 / 3000 | 0 | 0 |
| AMB-1 | 1.3.3 | 128 | 45 | 20 | 3.11 | 8 | 63.5 | — | 0 | 0 / 3000 | 720 | 689 |
| FMini-1 | 2.6.0 | 128 | 45 | 20 | 2.42 | 8 | 69.0 | — | 39 | 0 / 3000 | 76 | 1372 |
| OberVave | 4.0 | 128 | 45 | 20 | 4.83 | 8 | 87.4 | — | 166 | 1097 / 3000 | 394 | 446 |
| Mutable Dreams | 2.5 | 128 | 45 | 20 | 4.32 | 8 | 89.4 | 62.3 | 30 | 335 / 3000 | 396 | 609 |
| X0X | 1.3.1 | 128 | 45 | 20 | 2.64 | 8 | 58.5 | — | 17 | 0 / 3000 | 2 | 0 |
| CoralFlower | 8.0.2 | 128 | 45 | 20 | 7.03 | 8 | 89.8 | — | 1136 | 1721 / 3000 | 85 | 140 |
| Clipper | 1.3.1 | 128 | 45 | 20 | 4.04 | 8 | 88.4 | 35.1, 34.6 | 48 | 578 / 3000 | 32 | 553 |
| FRASIL | 3.5 | 128 | 45 | 20 | 3.41 | 8 | 74.7 | — | 58 | 0 / 3000 | 369 | 689 |

All 12 firmwares produced output. Felucca was the only baseline run with
three clean attacks, zero incomplete blocks and no DMA warnings. The short
trial measured a median onset of 28.21 ms with the screen active. A separate
three-note, 15-second trial through `latency.py` without screen updates gave
27.48 ms and no gaps. These runs differ in duration and workload.

## Alternate profiles and longer trials

FMini-1 and X0X showed no further gaps or DMA warnings in seven seconds of
load at 55 MHz / 28 ms / 256 frames. Both still had incomplete blocks before
that phase. Skiff's DMA count dropped at 50 MHz but its producer still fell
behind. SLOOP and JIANT FM missed 20% and 36% of stress blocks respectively
even at 40 MHz / 36 ms / 256 frames. A larger queue alone is unlikely to
fix sustained shortfalls. Neither CPU time nor peak level alone establishes
smooth playback.

| Firmware | Version | Frames | MHz | Lead ms | Ready s | Load s | CPU % | Clean attacks ms | Gaps before | Gaps under load | DMA before | DMA under load |
|---|---|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|
| Felucca | 1.8.5 | 128 | 45 | 16 | 3.41 | 25 | 75.7 | 22.9, 23.1, 22.0, 24.4, 23.9 | 0 | 15 / 9375 | 0 | 0 |
| FMini-1 | 2.6.0 | 256 | 55 | 28 | 2.46 | 7 | 85.1 | 36.0 | 30 | 0 / 1312 | 0 | 0 |
| AMB-1 | 1.3.3 | 256 | 55 | 28 | 3.33 | 7 | 69.1 | — | 0 | 0 / 1312 | 757 | 602 |
| X0X | 1.3.1 | 256 | 55 | 28 | 3 | 7 | 63.7 | — | 10 | 0 / 1312 | 0 | 0 |
| SLOOP | 2.8.5 | 256 | 40 | 36 | 4.29 | 6 | 89.5 | 50.7 | 48 | 225 / 1125 | 0 | 0 |
| JIANT FM | V10.9.26 | 256 | 40 | 36 | 6.2 | 6 | 89.9 | — | 259 | 404 / 1125 | 0 | 0 |
| Skiff | 2.8 | 256 | 50 | 24 | 4.45 | 6 | 91.0 | 29.9 | 28 | 86 / 1125 | 0 | 6 |
| Felucca | 1.8.5 | 128 | 45 | 20 | 3.49 | 60 | 74.8 | 29.4, 28.2, 27.8, 28.1, 26.9, 26.4 | 0 | 6 / 22500 | 0 | 0 |
| Felucca | 1.8.5 | 256 | 45 | 24 | 3.49 | 60 | 73.6 | 30.9, 31.4, 30.5, 30.3, 30.0, 32.7 | 0 | 0 / 11250 | 0 | 0 |

At 45 MHz with 128 frames, reducing Felucca to 16 ms delivered 23.15 ms
median onset but missed 15 blocks in 25 seconds of stress. At 20 ms it missed
six of 22,500 stress blocks in the one-minute run (27.91 ms median). With
256 frames and 24 ms it missed 0 of 11,250 stress blocks (30.68 ms median).
The latter profile also halves the pitch bend event rate, so this comparison
includes both block scheduling and a change in MIDI traffic.

The peak temperature sampled after a run was 53.1 °C. No input MIDI drops were
reported. The Pi reported no throttling flags before or after testing.

## Reproducing the comparison

Build with [the Pi instructions](LIVE.md#build-from-windows). In a new working
directory on the Pi, copy the archive, `tools/latency.py`, `tools/bench-firmware.py`
and the .fwsc files from `firmware/community/` directly into that directory.
The probe uses the packaged catalog and included Felucca. Run one command at
a time and keep the same host workload. The second group changes multiple
settings together. It tests candidate profiles, without isolating each
variable. Changing clock speed can also change the sound.

~~~sh
python3 -m zipfile -e RF-FM1-linux-aarch64.rfplugin unpacked
python3 -u bench-firmware.py
python3 -u bench-firmware.py --lead 16 --notes 5 --stress 25 Felucca
python3 -u bench-firmware.py --block 256 --mhz 55 --lead 28 --notes 2 --interval 2.7 --stress 7 FMini-1 AMB-1 X0X
python3 -u bench-firmware.py --block 256 --mhz 40 --lead 36 --notes 2 --stress 6 SLOOP "JIANT FM"
python3 -u bench-firmware.py --block 256 --lead 24 --mhz 50 --notes 2 --stress 6 Skiff
python3 -u bench-firmware.py --notes 6 --stress 60 Felucca
python3 -u bench-firmware.py --block 256 --lead 24 --notes 6 --stress 60 Felucca
~~~

The probe prints one JSON record per run. It checks firmware identity and
reports measurements even if gaps occur. An exit status of zero means the
test completed. Evaluate gaps, DMA, drops, signal and attack counts separately.
