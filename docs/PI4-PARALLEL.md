# RF-FM1 0.3.9 on Raspberry Pi 4B

**CoralFlower 8.0.2 still cannot sustain real time.** The automatic mix
workers disabled themselves on this Pi and the existing nine firmware
profiles are unchanged.

The reference is [0.3.8](PI4-DSP.md), commit `aedd24c`. The test ran
on a 1.8 GHz Pi 4B on 16 December 2026 with RackForge Core still running.
The native test host loaded the package from an isolated directory.
The packaged Linux ARM64 archive has SHA-256
`445c75be89e323ee01515bcb81322fa521b71079786f11ac8447f55a33c1f845`.

## What runs concurrently

The firmware's CPUs still access shared RAM and peripherals in guest order.
The ARM64 JIT recognizes two complete decoded loops, a 19-instruction
wavetable oscillator and a 14-instruction stereo mix. During the reference
score a diagnostic build reported no jobs in the emulated FFT/vector,
EQ or sample-rate conversion peripherals. The loops run on the emulated
CPUs themselves.

* The oscillator reads the logarithmic and exponential tables, updates
  phase and bias with 32-bit wrapping arithmetic, and accumulates samples.
* The stereo mix applies signed 32-bit gains to two planar channels with
  wrapping 64-bit accumulation, a logical shift and the final carry bit.
  When the current CPU budget will split a batch, the renderer can send
  a copy of later inputs to another physical core while processing the
  current frames. A worker never accesses guest memory. There is one
  job slot and one reply slot per guest CPU. The renderer never waits
  for a reply. It compares both gains and the four source words for each
  frame before accepting a result. Late or stale data costs a local mix.
* Each accelerated batch covers at most 32 complete iterations. RAM
  bounds, overlap, watched code words, register usage, branch target and
  the runner's remaining budget gate the fast paths. Partial iterations,
  probes inside a loop and incompatible memory layouts use ordinary JIT
  code. Existing RAM code guards still run first.
* The Pi build passes two stereo samples and the source phase through the
  existing bounded audio queue. The host callback completes interpolation
  while the producer works on later audio. This preserves the requested
  queue depth, MIDI boundaries and source sample count. Linux chooses
  physical CPUs according to the available CPU set. There is no affinity
  change or new lock in the callback.

The early prototype kept sending work throughout playback. It used
36,952 of 442,768 submitted stereo frames (8.3%) in a paced run. The
production policy evaluates each guest CPU separately. After at least
4,096 submitted frames, a hit rate below 50% closes the work queue and
the helper exits. The threshold is a heuristic to limit wasted work.
The native kernels and output interpolation remain enabled. The JIT
compiler workers from 0.3.8 are separate from the mix helpers.

## CoralFlower 8.0.2

At 55 MHz the lab rendered a four-second score in 128-frame requests
after startup. Both comparison orders yielded the same WAV bytes,
218,760,000 CPU0 and 125,860,484 CPU1 instructions and zero virtual
DMA warnings. The forced modes produced the same WAV and counters.

| Run | Reference speed | Candidate speed |
|---|---:|---:|
| Reference first | 0.89× | 0.88× |
| Candidate first | 0.88× | 0.88× |
| Forced mix worker | — | 0.86× |
| Local mix only | — | 0.87× |

The candidate processed 350,599 wavetable iterations and 352,685 stereo
frames in native loops including startup. Both guest CPUs stopped
submitting mix jobs in each automatic run. In the first run, 3,191 of
8,207 submitted frames were reused before the cutoff. With the helpers
forced on, 11,378 of 171,957 submitted frames were reused (6.6%). The
gain from doing the multiply-adds elsewhere could not cover the cost
of copying and validating inputs and waking a thread. These short runs
show no sustained improvement in offline throughput.

The paced test used 48 kHz stereo, 256-frame callbacks, a 28 ms queue,
55 MHz, the active panel, two isolated notes 2.7 seconds apart and eight
seconds of four-note chords with pitch bend every block. Incomplete
blocks measure host starvation. The DMA counter belongs to the emulated
device. Live event timing can diverge once the host runs short of audio.
The host sent synthetic MIDI and did not measure keyboard or physical
audio latency.

| Run | Build | Before chords | Chords | Total | DMA | Dropped MIDI | Callback p99 µs |
|---|---|---:|---:|---:|---:|---:|---:|
| A1 | 0.3.8 | 46 | 394 | 440 | 45 | 0 | 60.8 |
| A2 | 0.3.9 | 44 | 334 | 378 | 23 | 0 | 65.9 |
| B1 | 0.3.9 | 38 | 438 | 476 | 55 | 0 | 909.9 |
| B2 | 0.3.8 | 51 | 398 | 449 | 42 | 0 | 200.3 |

The two automatic runs totalled 854 incomplete blocks versus 889 for
0.3.8, with 78 versus 87 DMA warnings. One trial improved and the other
regressed. The high callback p99 in B1 was below the 5,333 µs budget,
but the host still ran out of samples. Only one attack per run passed
the onset checks. These results do not support a live profile or a
latency claim.

A separate diagnostic run forced both DSP workers to stay active. They
used 128.65 and 17.59 ms of CPU over eight seconds, compared with
7,137.51 ms for the render thread. At the start of stress Linux reported
cores 3 and 0 for the DSP workers and core 2 for the renderer. These
are snapshots. Linux migrated the threads during playback. The run had
499 incomplete blocks and 32 DMA warnings. Of the 431,808 frames sent
to the helpers, 33,869 contributed to the mix. The next performance
target is a larger unit of independent work than a suffix of a 32-frame
mix. Any change to the boundary between guest CPUs must still preserve
shared memory ordering and the timing of interrupts.

## Regression checks

All twelve images matched the reference WAV, CPU instruction counters
and virtual DMA counts at a common 45 MHz. At that clock CoralFlower
rendered at 0.92× on both revisions with 159 DMA warnings each. The
live regression used the nine tuned profiles with their individual
clocks. The table records the first pass including failures.

| Firmware | MHz | Queue ms | CPU % | Gaps | DMA | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 89.5 | 0 | 0 | 0 |
| FRASIL | 78 | 26 | 75.4 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 65.3 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 73.9 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 66.2 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 64.9 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 51 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 44.4 | 0 | 0 | 0 |
| X0X | 55 | 14 | 48.1 | 2 | 0 | 0 |

In a separate check Felucca produced identical post-ready host PCM with
both packages. Its SHA-256 was
`80dd894320652a3ef183816c69622d7ac5b0d5b0dc73b54f4d8e15a10f3f10b9`.
All 107 ARM64 core tests passed. The new tests compare the scalar JIT
and both native loops on partial batches, check signed overflow and
input changes, and reject overlap, short windows and watched code.
The Windows workspace passed 11 tests plus nine plugin tests with the
Pi feature. The interpolation test checks seven rates from 22.05 kHz
to 192 kHz across irregular MIDI boundaries.

X0X reported two incomplete blocks during stress in the initial suite,
so the strict suite failed. Two further candidate runs and one reference
run with PCM hashing had no gaps, DMA warnings or dropped events and
all three hashes matched. The initial issue did not reproduce. Its cause
is unresolved.

## Reproduction

Follow the [Pi build instructions](LIVE.md) for both revisions and the
[firmware setup](PI4-JIT.md#reproduce). Use an isolated directory with
the labs named `ref` and `rf-fm1-lab` and the packages extracted to
`stock` and `candidate`. Run the tests one at a time. The default
mix policy is automatic. Set `RF_FM1_DSP_MODE=serial` for local mixing
or `RF_FM1_DSP_MODE=parallel` to disable the reuse cutoff. Both retain
the native loops and the Pi output interpolation path. Use
`RF_FM1_JIT_STATS=1` to print counters on shutdown.

~~~sh
RF_FM1_JIT_STATS=1 python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coralflower-8.0.2.fwsc
./ref coralflower-8.0.2.fwsc reference.wav 128 1 jit 55
for mode in parallel serial; do
  RF_FM1_DSP_MODE=$mode RF_FM1_JIT_STATS=1 ./rf-fm1-lab coralflower-8.0.2.fwsc "$mode.wav" 128 1 jit 55
  cmp reference.wav "$mode.wav"
done
for pkg in stock candidate candidate stock; do
  python3 bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 CoralFlower
done
RF_FM1_DSP_MODE=parallel RF_FM1_JIT_STATS=1 python3 bench-firmware.py --package candidate --thread-stats --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 CoralFlower
python3 compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean "Mutable Dreams" FRASIL AMB-1 "JIANT FM" SLOOP Skiff FMini-1 Felucca X0X
for pkg in stock candidate; do
  python3 bench-firmware.py --package "$pkg" --defaults --block 256 --notes 1 --interval 2 --stress 3 --pcm-hash --require-clean Felucca
done
for pkg in candidate stock candidate; do
  python3 bench-firmware.py --package "$pkg" --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --pcm-hash X0X
done
~~~
