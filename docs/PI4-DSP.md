# RF-FM1 0.3.8 on Raspberry Pi 4B

**CoralFlower 8.0.2 still misses playback deadlines.** The nine tuned
profiles remain unchanged. CoralFlower still uses the general fallback
of 45 MHz and 20 ms unless the user overrides it.

Measured 16 December 2026 on a 1.8 GHz Raspberry Pi 4B running 64-bit
Linux. RackForge Core stayed running. The test host loaded the library
from a temporary copy of the plugin. Reference build [0.3.7](PI4-SYNC.md)
is commit `7d54b5a`. The 0.3.8 Linux package has SHA-256
`75a132e091bf2a4d77e7325d72620767f1932f083368f08bf95cf40259d7aed9`.

## Changes to the ARM64 code generator

A sample profile of the reference render found 118 samples in the busiest
identified CPU1 block out of 15,528 total. This wavetable loop accounted
for less than 1% of samples. The changes therefore target repeated work
in many blocks.

* DSP calls check the complete stack frame before a direct RAM transfer.
  A push checks the code flags of every affected word. Watched writes
  and frames outside RAM use the ordinary instruction helper.
* Registers w10 through w13 hold the RAM base and the last legal byte,
  halfword and word offsets. Linked blocks reuse these values. Each
  helper return reloads them. The checks for short and empty windows
  remain in place.
* An adjacent wrapping integer multiply and add can use one ARM64
  `MADD` when the addition overwrites the product and reads an independent
  addend. This preserves two guest instructions. Probe copies, paired
  instructions and additions that double the product stay separate.

## Physical CPU use

On Linux ARM64 with at least three available CPUs, each emulated CPU
can start one compiler thread for ordinary blocks in flash. After 16
visits, the renderer can submit a copy of the decoded instructions.
Each compiler has a queue of 16 jobs and 64 reply slots. At the normal
32-visit threshold the renderer checks for a completed result. A full
queue, missing worker, slot collision or late result leaves synchronous
compilation available. A cache reset discards all outstanding replies.

The helpers emit code from owned inputs. The render thread alone
executes the emulated CPUs, accesses their shared RAM, advances timers
and publishes executable code. The panel has a separate thread. Linux
chooses the cores within the process's existing CPU permissions.
In preliminary tests the same render pinned to individual cores ranged
from 0.74× to 0.88×, with the host also running. No fixed affinity or
system scheduler change was applied.

For CoralFlower the instrumented run showed the following CPU times.
The first column includes boot, warmup and the two isolated notes.
The stress interval lasted eight seconds. Last-CPU samples show
migration, so they cannot establish exclusive use of any core.

| Thread | Before stress ms | Stress ms | CPU at start | CPU at end |
|---|---:|---:|---:|---:|
| Render | 8439.58 | 7108.43 | 3 | 1 |
| Panel | 63.10 | 78.79 | 1 | 3 |
| JIT0 | 141.14 | 25.05 | 2 | 3 |
| JIT1 | 71.97 | 19.06 | 1 | 0 |

Across both JITs the renderer consumed 1,917 of 6,954 queued results.
The rest include blocks that never reached the threshold, collisions
and late results. During chords the two compiler threads took 44.11 ms
combined. The renderer consumed 98.3% of measured plugin CPU time.
Even perfect scheduling of the background work alone would leave most
of the cost of running the DSP on the render thread.

## CoralFlower 8.0.2

The fixed four-second score used a 55 MHz emulated clock, 128-frame
render requests and two seconds of startup. The second run reversed
the order of the executables.

| Trial | 0.3.7 speed | 0.3.8 speed | Change |
|---|---:|---:|---:|
| Reference first | 0.87× | 0.88× | +1.1% |
| Candidate first | 0.85× | 0.89× | +4.7% |

All four WAV files were byte-identical. Both revisions executed
218,760,000 CPU0 and 125,860,484 CPU1 instructions with zero virtual
DMA warnings. Even at 0.89×, four seconds of audio took about 4.5 seconds
to synthesize.

The native ABI test requested stereo at 48 kHz in 256-frame blocks with
the panel active, a 28 ms queue and the same 55 MHz clock. It sent two
isolated notes 2.7 seconds apart, then eight seconds of four-note chords
with pitch bend each block. An incomplete block counts a host buffer
with missing samples. Virtual DMA warnings describe the emulated device.
A paced run that falls behind can change the timing of later MIDI events.

| Order | Build | Ready s | Before chords | During chords | Total incomplete | DMA | Dropped MIDI |
|---|---|---:|---:|---:|---:|---:|---:|
| A1 | 0.3.7 | 4.47 | 62 | 459 | 521 | 26 | 0 |
| A2 | 0.3.8 | 4.32 | 44 | 423 | 467 | 55 | 0 |
| B1 | 0.3.8 | 4.35 | 36 | 333 | 369 | 45 | 0 |
| B2 | 0.3.7 | 4.46 | 61 | 525 | 586 | 52 | 0 |

Total incomplete blocks fell from 1,107 to 836 across the two runs per
version (24.5%). The individual improvements ranged from 10.4% to
37.0%. Combined virtual DMA warnings rose from 78 to 100, all during
chords. With only one qualifying attack per run and frequent missing
samples, the onset measurements cannot establish a reliable keyboard
latency. The host used synthetic MIDI and did not measure physical MIDI
or audio hardware.

A useful next experiment is to measure the time spent **executing** the
CPU1 DSP in each active slice, then test a parallel path only for kernels
whose complete input and output regions can be isolated. Such a path
would need the same sample, register, timer and interrupt results as
the serial implementation.

## Other firmware checks

The fixed-score comparison at a common 45 MHz checks WAV bytes, both
instruction counters and virtual DMA counts. It deliberately ignores
per-firmware clock profiles. All twelve images matched 0.3.7. In
particular CoralFlower reached 0.93× at that clock but had 159 DMA
warnings on both builds. Lowering the clock did not solve playback.

| Firmware file | 0.3.7 | 0.3.8 | DMA on both |
|---|---:|---:|---:|
| amb-1.3.3.fwsc | 2.25× | 2.30× | 400 |
| clipper-1.3.1.fwsc | 1.64× | 1.65× | 187 |
| coralflower-8.0.2.fwsc | 0.89× | 0.93× | 159 |
| felucca-1.8.5.fwsc | 2.19× | 2.26× | 0 |
| fmini-2.6.0.fwsc | 3.06× | 3.09× | 416 |
| frasil-3.5.fwsc | 1.85× | 1.84× | 309 |
| jiant-V10.9.26+3279e2b3.fwsc | 1.06× | 1.11× | 0 |
| mutable-2.5.fwsc | 1.44× | 1.45× | 329 |
| obervave-4.0.fwsc | 1.28× | 1.28× | 287 |
| skiff-2.8.fwsc | 1.59× | 1.70× | 416 |
| sloop-2.8.5.fwsc | 1.45× | 1.50× | 0 |
| x0x-1.3.1.fwsc | 2.51× | 2.60× | 0 |

The live regression check used the nine tuned defaults instead, at
48 kHz and 256 frames. The note and chord sequence was the same
as for CoralFlower. X0X used a programmed kick and transport.
CPU is combined worker time as a percentage of a single core.

| Firmware | Clock MHz | Queue ms | CPU % | Incomplete blocks | DMA | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 88.6 | 0 | 0 | 0 |
| FRASIL | 78 | 26 | 76.6 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 64.6 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 74.2 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 66.0 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 64.2 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 50.0 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 43.0 | 0 | 0 | 0 |
| X0X | 55 | 14 | 46.9 | 0 | 0 | 0 |

The Pi passed 103 core unit tests and five selected SoC tests covering
strict clock costs, core 1 budgets and release timing. On Windows the
workspace passed 11 tests and the plugin passed nine with the Pi feature
enabled. The native ARM64 code was exercised on the Pi.

## Reproduction

Build each revision with the [Pi build script](LIVE.md). Use the
[firmware setup](PI4-JIT.md#reproduce) in an isolated directory with
the reference lab named `ref`, the candidate named `rf-fm1-lab`,
and the extracted packages named `stock` and `candidate`. Run each
measurement on its own with the same RackForge host load.

~~~sh
python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coralflower-8.0.2.fwsc
for pkg in stock candidate candidate stock; do
  python3 bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 CoralFlower
done
RF_FM1_JIT_STATS=1 python3 bench-firmware.py --package candidate --thread-stats --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 CoralFlower
python3 compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean "Mutable Dreams" FRASIL AMB-1 "JIANT FM" SLOOP Skiff FMini-1 Felucca X0X
~~~

The diagnostic switch reads Linux `/proc/self/task` at the beginning
and end of stress. Each row has CPU milliseconds since thread creation
before the chords, CPU milliseconds during stress, and the two sampled
processor IDs. The environment variable prints job counts at shutdown.
Separate the diagnostic pass from the timed comparison.
