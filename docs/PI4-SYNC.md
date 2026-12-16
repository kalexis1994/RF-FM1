# RF-FM1 0.3.7 on Raspberry Pi 4B

**CoralFlower 8.0.2 still needs more CPU time than this Pi can deliver.**
The 0.3.7 package keeps the nine existing firmware profiles. The other
images retain the 45 MHz, 20 ms fallback. The experiments below used
explicit clock and queue overrides for CoralFlower.

Measured 16 December 2026 on a Pi 4B at 1.8 GHz. The tests used isolated
files and left the installed RackForge Core running. The archive SHA-256 is
`1e0ffdc79b93e8d49966c77c71be49ccf919245780c0cc9660a4498b8582786d`.

## CoralFlower

The reference is [0.3.6](PI4-CORAL.md), commit `bc64639`. The lab played
a four-second melody after two seconds of startup, at 55 MHz with the
same guest schedule and 128-frame render requests. The second trial
reversed the order of the executables.

| Trial | 0.3.6 speed | 0.3.7 speed | Throughput gain |
|---|---:|---:|---:|
| Reference first | 0.73× | 0.85× | 16.4% |
| Candidate first | 0.73× | 0.84× | 15.1% |

Both builds produced the same WAV bytes, 218,760,000 CPU0 instructions,
125,860,484 CPU1 instructions and zero virtual DMA warnings in both trials.
The new lab still needed about 4.7 seconds to render four seconds of audio.

For the live comparison a native ABI host requested stereo audio at
48 kHz, in 256-frame blocks, with the panel active and a 28 ms queue.
It sent two isolated notes 2.7 seconds apart, then eight seconds of
four-note chords with pitch bend every block. An incomplete block means
the plugin could not supply all the requested samples. A virtual DMA
warning means the emulated device detected an apparently unfilled buffer.
The two counters measure different problems.

| Build | Ready s | Incomplete before chords | During chords | Total | DMA | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| 0.3.6 | 4.68 | 157 | 570 | 727 | 0 | 0 |
| 0.3.7 | 4.44 | 68 | 548 | 616 | 5 | 0 |

The total fell 15.3%, with most of that improvement before chord stress.
During chords the reduction was 3.9%. Only one candidate attack qualified
for latency measurement and none qualified on the reference. This is
insufficient for a reliable live latency estimate.

The paced host sends events as playback advances. Once a run falls behind,
the emulated timing of subsequent live events can differ. Use the fixed
score above for audio equivalence. These runs do not measure physical
MIDI, USB, the audio interface or DAC latency.

A separate check increased the queue to 48 ms and sent four isolated
notes 2.7 seconds apart. Before chord stress, there were 90 incomplete
blocks at 51 MHz and 45 at 55 MHz, with zero virtual DMA warnings in
both cases. Only three of four attacks qualified at either clock.
Increasing the queue did not make isolated notes reliable.

## Where the time goes

A diagnostic build sampled program counters at CPU0 slice boundaries.
In the four-second reference render about 101,000 of 218,760 slices began
inside the same ten-instruction loop. CPU0 was waiting for a queue index,
a status flag or a TIMER4 deadline inside an interrupt handler. CPU1 was
doing substantial DSP work. The emulator's ordinary TIMER4 idle skip is
disabled in interrupt handlers.

* CPU0 now recognizes the decoded loop in immutable flash. It caches the
  instruction layout and register assignments. Each visit rechecks RAM,
  the counter address, elapsed time, the PC limits and any values loaded
  before CPU1 ran. The shortcut stops at the next timed event or slice
  boundary, whichever comes first. It reconstructs the next PC, registers,
  subtraction flags and instruction count. CPU1 still receives exactly
  the cycles spent by CPU0.
* CPU1 can complete a three-instruction poll without entering compiled
  code when a RAM read leaves the registers unchanged and the branch
  returns to the same PC. A change to the code version, mailbox, interrupt
  state or lock conditions routes execution back through the runner.
* Both paths depend on the decoded operations and runtime checks. They
  use the existing loop-skip switch. The slice size remains 1,024
  instructions. No firmware binary or Raspberry Pi clock was changed.

A separate instrumented development build at 60 MHz reported about
200 ms of CPU0 work and 175 ms of CPU1 work during several 250 ms
intervals of chord stress. These are sequential host costs and include
instrumentation overhead. Eliminating the remaining queue checks alone
is unlikely to cover the shortfall. The next profiling target is the
active DSP code on both cores, measured separately from idle time.

## Regression checks

The ARM64 test runners reported zero failures in 100 core tests and 168
SoC tests. Two SoC tests return early when the optional SID package is
absent, as it was here. The new tests cover all entry and exit phases,
timer wrap, old register contents, a deadline before the end of a slice,
a changed mailbox and self-modifying RAM code. The existing randomized
two-core comparison also passed. The Rust release tests passed on Windows
with the workspace defaults and with the plugin's `pi4-jit` feature.

At a common 45 MHz, all twelve images produced identical WAV files,
guest instruction counts on both cores and virtual DMA counts across
versions. These are single paired trials. Small speed changes in either
direction need repeated runs to quantify. The fixed clock isolates the
compiler and scheduler from the profiles.

| Image | 0.3.6 | 0.3.7 | Change | DMA |
|---|---:|---:|---:|---:|
| amb-1.3.3 | 2.28× | 2.22× | -3% | 400 |
| clipper-1.3.1 | 1.72× | 1.67× | -3% | 187 |
| coralflower-8.0.2 | 0.82× | 0.92× | +12% | 159 |
| felucca-1.8.5 | 2.19× | 2.23× | +2% | 0 |
| fmini-2.6.0 | 3.00× | 3.02× | +1% | 416 |
| frasil-3.5 | 1.86× | 1.87× | +0% | 309 |
| jiant-V10.9.26+3279e2b3 | 1.10× | 1.06× | -4% | 0 |
| mutable-2.5 | 1.53× | 1.47× | -4% | 329 |
| obervave-4.0 | 1.30× | 1.27× | -2% | 287 |
| skiff-2.8 | 1.72× | 1.68× | -2% | 416 |
| sloop-2.8.5 | 1.51× | 1.49× | -1% | 0 |
| x0x-1.3.1 | 2.62× | 2.59× | -1% | 0 |

All nine existing profiles passed the 48 kHz, 256-frame live check with
their own clocks, two isolated notes and eight seconds of stress. X0X
used a programmed kick and transport. CPU is combined worker time as a
percentage of a single Pi core. Mutable Dreams had little headroom.
FRASIL has a slow, quiet attack and AMB-1 plays before input, so these
two patches are poor indicators of keyboard latency.

| Firmware | MHz | Queue ms | Ready s | CPU % | Median onset ms | Gaps | DMA | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Mutable Dreams 2.5 | 69 | 28 | 5.50 | 91.3 | 55.85 | 0 | 0 | 0 |
| FRASIL 3.5 | 78 | 26 | 5.00 | 77.9 | 249.44 | 0 | 0 | 0 |
| AMB-1 1.3.3 | 90 | 18 | 3.12 | 65.6 | — | 0 | 0 | 0 |
| JIANT FM V10.9.26 | 40 | 32 | 5.38 | 78.7 | 39.02 | 0 | 0 | 0 |
| SLOOP 2.8.5 | 40 | 22 | 3.81 | 68.8 | 35.46 | 0 | 0 | 0 |
| Skiff 2.8 | 52 | 22 | 4.33 | 70.2 | 28.93 | 0 | 0 | 0 |
| FMini-1 2.6.0 | 53 | 16 | 2.60 | 53.5 | 23.09 | 0 | 0 | 0 |
| Felucca 1.8.5 | 42 | 12 | 2.95 | 46.1 | 20.2 | 0 | 0 | 0 |
| X0X 1.3.1 | 55 | 14 | 2.61 | 50.1 | PLAY 50.98 | 0 | 0 | 0 |

## Reproduction

Build the reference and candidate with [the Pi script](LIVE.md). Save
the reference lab as `ref` and extract the package to `stock`. Name the
candidate lab `rf-fm1-lab` and extract its package to `candidate`. Follow
the [firmware setup](PI4-JIT.md#reproduce). Run tests one at a time.

~~~sh
python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coralflower-8.0.2.fwsc
for pkg in stock candidate; do
  python3 bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 CoralFlower
done
for mhz in 51 55; do
  python3 bench-firmware.py --package candidate --block 256 --notes 4 --interval 2.7 --stress 1 --mhz "$mhz" --lead 48 CoralFlower
done
python3 compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean "Mutable Dreams" FRASIL AMB-1 "JIANT FM" SLOOP Skiff FMini-1 Felucca X0X
~~~

The prepare script now returns a workspace containing both patched
crates. To build the ARM64 unit tests from Windows, run the following
after a successful package build. Copy the two test executables to the
Pi and run each with `--test-threads=2`.

~~~powershell
$pi = py -3 tools/prepare-pi-jit.py
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "$PWD/tools/zig-pi4.cmd"
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C target-cpu=cortex-a72"
cargo test --offline --manifest-path "$pi/Cargo.toml" --workspace --lib --release --no-run --target aarch64-unknown-linux-gnu
~~~
