# RF-FM1 0.3.17 on Windows x64

| Firmware | Emulated clock | Requested audio queue |
|---|---:|---:|
| JIANT FM V10.9.26 | 90 MHz | 16 ms |
| CoralFlower 8.0.2 | 90 MHz | 20 ms |
| Other builds | 240 MHz | 16 ms |

The two profiles match the full SHA-256 of the local file. A session can
restore its saved clock and queue length. Check both in Engine if a previous
session still runs at 240 MHz. Changing the clock restarts the emulated
instrument and can change the sound. Save any edits before doing so.

At 48 kHz, a 16 ms queue can hold only one full 512-frame callback.
Jiant ran short twice in a 20-second trial when callbacks arrived close
together. Both Windows profiles now reserve two blocks, rounded up to
the next whole millisecond. The extra minimum is capped at 24 ms. One
whole block must always fit. Higher user settings still take precedence.
Engine shows the effective length when it exceeds the requested length.
Neither profile injects notes during startup. The emulated clock does
not set the audio sample rate.

| Host block at 48 kHz | Jiant effective queue | CoralFlower effective queue |
|---|---:|---:|
| 128 or 256 frames | 16 ms | 20 ms |
| 480 frames | 20 ms | 20 ms |
| 512 frames | 22 ms | 22 ms |

## Emulator checks

The Windows build reuses the indexed decoder, timer and idle polling
shortcuts and peripheral handling from the Pi work. The x86-64 code
generator remains unchanged. The build script applies patches to a local
copy of the pinned sources. `-UpstreamJit` selects the unpatched emulator
for comparison. A plain Cargo build also uses the upstream emulator.

One pair of offline runs per score used the same 90 MHz clock, MIDI events,
44.1 kHz output and 128-frame blocks. The original and optimized renderers
produced identical WAV bytes, instruction counts on each emulated CPU
and zero DMA misses. This comparison does not imply that 90 MHz sounds
identical to 240 MHz.

| Firmware | Score | Original peak | Optimized peak |
|---|---|---:|---:|
| Jiant | Notes | 10.671 ms | 3.316 ms |
| Jiant | Chords | 14.613 ms | 3.878 ms |
| CoralFlower | Notes | 5.826 ms | 2.464 ms |
| CoralFlower | Chords | 9.824 ms | 7.259 ms |

## Paced playback

After preparing the local files as described in [the panel guide](PANEL.md),
run these checks separately from other builds in PowerShell 7.

```powershell
./tools/audition.ps1 -PrepareOnly
$package = 'target/audition/plugin-store/packages/org.rackforge.rffm1/0.3.17'
foreach ($block in 128,256,480,512) {
    py -3 tools/bench-firmware.py --package $package --files firmware/community --defaults --block $block --notes 2 --interval 1.5 --stress 12 --chord-ms 160 --gap-stats --require-clean 'JIANT FM' CoralFlower
    if ($LASTEXITCODE) { throw "Playback failed at $block frames" }
}
```

The test loads the installed DLL and uses a simulated 48 kHz host, with
panel updates, isolated notes, four-note chords and continuous pitch bend.
It fails on missing signal, incomplete blocks, guest DMA misses or dropped
events. Windows deadlines use the high-resolution performance counter.
Onset is measured in the output samples. It excludes USB MIDI, audio
driver buffering and hardware conversion.

The installed Windows package passed all eight combinations below with
zero incomplete blocks, DMA misses and dropped events. Each trial used
two isolated notes followed by 12 seconds of chords. The values below
are the two onset readings in milliseconds, rounded to one decimal.
They include the firmware's own attack and can vary by patch.

| Block size | JIANT FM | CoralFlower |
|---|---:|---:|
| 128 | 22.8 / 21.8 | 44.6 / 32.0 |
| 256 | 22.1 / 24.1 | 41.0 / 31.4 |
| 480 | 28.4 / 26.1 | 41.5 / 30.5 |
| 512 | 29.1 / 28.6 | 39.3 / 38.8 |

Long host stalls can still exhaust the reserve. Earlier 512-frame
trials with Jiant at 16 ms had seven and two incomplete blocks.
