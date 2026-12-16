# RF-FM1 0.3.5 on Raspberry Pi 4B

Measured 16 December 2026 on a Pi 4B Rev 1.4 at 1.8 GHz with RackForge Core
running separately. All comparisons used isolated files and a native ABI
host. No physical MIDI input, audio driver, USB buffer or DAC latency is
included. The plugin queue **is** included in reported attack times. The tested
Linux release archive has SHA-256
`a50bbe23261be61e79a8cbb6c7ade0a8650447182cccb59ea86e32d5258ada66`.

## Playback results

The Linux AArch64 package selects these profiles by full SHA-256. They
apply to the specific versions in the table below. An unknown build uses
the original 45 MHz / 20 ms fallback without synthetic startup events.
Restored state or an explicit setting can override the defaults.

Stereo at 48 kHz, 256 frames, panel requested continuously, one instance.
The initial run used three notes spaced 2.7 seconds apart and 12 seconds
of four-note chords and continuous pitch bend. X0X used one kick step
and transport instead. All six trials had zero incomplete output blocks,
virtual DMA warnings and MIDI drops. CPU includes both plugin workers and
is expressed relative to one core. These results describe the initial patch.

| Firmware | MHz | Queue ms | Ready s | CPU % | Median note onset or PLAY ms |
|---|---:|---:|---:|---:|---:|
| SLOOP | 40 | 22 | 3.81 | 69.2 | 35.79 |
| JIANT FM | 40 | 32 | 5.59 | 81 | 38.54 |
| Skiff | 52 | 22 | 4.24 | 67.7 | 29.23 |
| FMini-1 | 53 | 16 | 2.69 | 55.8 | 23.4 |
| Felucca | 42 | 12 | 3.01 | 47.8 | 19.88 |
| X0X | 55 | 14 | 2.63 | 49.9 | PLAY 50.98 |

### Sustained load at 256 frames

A second set of runs on the final package extended the chord and bend
workload to 45 seconds per firmware. All four runs registered 755 note
attacks including the initial probes. Each delivered 1,350 screen updates
during stress, without incomplete blocks, virtual DMA warnings or dropped
MIDI in either phase. The reported latency is the median of the three
isolated attacks before the chord stress.

| Firmware | CPU % | Clean attacks ms | Late host maximum ms |
|---|---:|---|---:|
| JIANT FM | 80.4 | 40.146, 37.896, 38.542 | 1.73 |
| SLOOP | 68.1 | 35.125, 35.792, 36.438 | 0.72 |
| Skiff | 68.6 | 28.625, 29.229, 29.896 | 1.25 |
| FMini-1 | 56 | 22.792, 23.396, 24.083 | 2.05 |

### Short 128-frame check

At the original 128-frame period, all six passed an eight-second stress
segment without incomplete blocks, virtual DMA warnings or MIDI drops.
Pitch bend is sent every block, doubling its message rate. With notes
spaced 1.8 seconds apart, only the first FMini-1 attack qualified. Longer
runs at 256 frames provide the stronger evidence for live use.

| Firmware | CPU % | Attack or PLAY ms | Clean note attacks |
|---|---:|---:|---:|
| JIANT FM | 83.6 | 40.15 | 3/3 |
| SLOOP | 71.6 | 38.25 | 3/3 |
| Skiff | 70.2 | 28.81 | 3/3 |
| FMini-1 | 57.7 | 23.46 | 1/3 |
| Felucca | 48.9 | 20.08 | 3/3 |
| X0X | 50.1 | PLAY 53.65 | — |

## Isolating the compiler change

A separate six-second stress run kept the queue, virtual clock, initial
firmware state and 256-frame block size fixed across both implementations.
There were two isolated notes 1.8 seconds apart before stress. Incomplete
blocks include the first note and any time spent refilling the queue.
The column before stress is a subset of the new total. The new JIT alone
still has cold paths. Exercising the known synth builds during the loader
and tuning the queue and clock produced the playback results above.

| Firmware | MHz | Queue ms | Old total | New total | New before stress | New CPU % |
|---|---:|---:|---:|---:|---:|---:|
| SLOOP | 45 | 22 | 397 | 7 | 7 | 72.4 |
| JIANT FM | 45 | 22 | 805 | 43 | 20 | 88.1 |
| Skiff | 52 | 22 | 305 | 9 | 9 | 69 |
| FMini-1 | 53 | 20 | 17 | 0 | 0 | 55.9 |

### Offline equivalence

The unpaced lab renders a four-second melody after two seconds of discarded
audio. Both executables ran at 45 MHz in JIT mode and produced byte-identical
WAV files for every row. Guest instruction counts on both cores and DMA
counters matched too. The speed columns show audio seconds per wall second.
One paired trial per image gives an approximate throughput change. DMA is
the virtual half-buffer heuristic at this fixed clock. A high render speed
alone cannot establish glitch-free playback.

| Firmware | Upstream | Pi JIT | Gain | DMA |
|---|---:|---:|---:|---:|
| AMB-1 1.3.3 | 1.55× | 2.26× | 46% | 400 |
| Clipper 1.3.1 | 1.07× | 1.64× | 53% | 187 |
| CoralFlower 8.0.2 | 0.45× | 0.69× | 53% | 159 |
| Felucca 1.8.5 | 1.39× | 2.15× | 55% | 0 |
| FMini-1 2.6.0 | 2.03× | 2.90× | 43% | 416 |
| FRASIL 3.5 | 1.33× | 1.76× | 32% | 309 |
| JIANT FM V10.9.26 | 0.62× | 1.01× | 63% | 0 |
| Mutable Dreams 2.5 | 1.09× | 1.49× | 37% | 329 |
| OberVave 4.0 | 0.82× | 1.16× | 42% | 287 |
| Skiff 2.8 | 1.04× | 1.62× | 56% | 416 |
| SLOOP 2.8.5 | 0.85× | 1.41× | 66% | 0 |
| X0X 1.3.1 | 1.94× | 2.50× | 29% | 0 |

## Implementation and checks

The ARM64 emitter keeps RAM accesses on the straight-line path. It places
bus calls, XIP reads, unlinked exits, code revalidation and budget exits
after the return. Labels, branch sites and literal references carry the
section and word index until final layout. The short-range test for odd
halfword stores uses a longer-range conditional branch. RAM code flags,
window checks, interrupt checks and the CPU0/CPU1 schedule are unchanged.
Contiguous immediate masks use one instruction where possible. Common
integer operations, addresses and comparisons use cached host registers
directly. Sources are resolved before destinations to preserve aliases.

The build uses the pinned upstream revision
`59842cab93571ad73a763165e5e730c0c946f928` under the upstream MIT license.
`tools/prepare-pi-jit.py` extracts just fm1-core from that Git revision and
applies `tools/pi4-jit.patch` under the ignored target directory. A Cargo
path override keeps fm1-isa and fm1-soc on the original Git source.
The build script enables the matching `pi4-jit` profiles. The original
checkout, Cargo cache and global configuration are left intact.
The final ARM64 core passed all 96 upstream tests on the Pi, including
differential tests against the interpreter.

### Core regression suite

After building on Windows, use the same linker to compile the patched
core tests. Copy the executable printed below into an isolated directory
on the Pi, grant it execute permission and run it with `--test-threads=2`.
Finish the tests before measuring real-time performance.

~~~powershell
$core = py -3 tools/prepare-pi-jit.py
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "$PWD/tools/zig-pi4.cmd"
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C target-cpu=cortex-a72"
cargo test --offline --manifest-path "$core/Cargo.toml" --release --no-run --target aarch64-unknown-linux-gnu
~~~

### Reproduce

Use the [Pi build instructions](LIVE.md). To keep a baseline, first build
with `-UpstreamJit` and copy the resulting lab binary to the isolated Pi
test directory as `ref`. Build again without that switch, then copy the
new lab binary, Linux package, `tools/compare-jit.py`, `tools/latency.py`,
`tools/bench-firmware.py` and the trusted .fwsc files. Only Felucca is
included in the package. Place the community files at the test directory
root. Include a copy of Felucca there for the offline comparison.

~~~sh
chmod +x ./ref ./rf-fm1-lab
python3 -m zipfile -e RF-FM1-linux-aarch64.rfplugin unpacked
python3 compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 bench-firmware.py --defaults --block 256 --interval 2.7 --stress 12 SLOOP "JIANT FM" Skiff FMini-1 Felucca X0X
python3 bench-firmware.py --defaults --block 128 --interval 1.8 --stress 8 "JIANT FM" SLOOP Skiff FMini-1 Felucca X0X
python3 bench-firmware.py --defaults --block 256 --interval 2.7 --stress 45 "JIANT FM" SLOOP Skiff FMini-1
~~~

Run one benchmark at a time. The comparison exits on a difference in
audio or machine counters. The real-time probe reports gaps, missed DMA,
MIDI drops and silence in JSON. Check those fields even if it exits
successfully. See [the baseline methodology](PI4-FIRMWARE.md) for details.
