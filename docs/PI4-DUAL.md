# RF-FM1 0.3.10 on Raspberry Pi 4B

**CoralFlower 8.0.2 still misses playback deadlines.** Automatic mode retired the CPU0 worker on this Pi. The nine tuned firmware profiles are unchanged.

Reference build [0.3.9](PI4-PARALLEL.md), commit `5b27776`.
Measurements were taken on 16 December 2026 on the 1.8 GHz Pi 4B using
isolated packages. RackForge Core remained running.

## How the CPUs overlap

The scheduler still gives CPU0 the first turn in each 1,024-instruction
slice. During a queue wait inside an interrupt handler, CPU0 may now
advance **future** turns on another physical core while the renderer runs
CPU1's current turn. CPU1 and the renderer retain exclusive access to
the live SoC. Only the read-only ten-instruction loop recognized by the
[existing timer optimization](PI4-SYNC.md) can run ahead. All other
CPU0 instructions and all device accesses keep their original order.

1. After a successful CPU0 wait, the renderer copies the decoded loop,
   PC, registers, three RAM address/value pairs, TIMER4 origin and
   frequency, and the expected starting cycle. The worker receives no
   live emulator pointers. It uses a private CPU and the same timer
   implementation to execute up to four prospective slices.
2. CPU1 runs normally. CPU0 takes its next tick and checks interrupts
   and device deadlines before trying to use a result. The renderer
   only considers full slices. It checks cycle alignment, the timer,
   the decoded loop, PC limits, registers, interrupt holds and all three
   RAM words. Invalid or unavailable results fall back to the original
   serial path. A reset invalidates pending work.
3. A commit changes just the two scratch registers, PC, subtraction flags
   and instruction count. The scheduler accounts for the exact number of
   cycles before running CPU1 again. Speculative work never writes RAM,
   advances a peripheral or appends audio. The renderer never waits for
   a prediction. The helper sleeps between batches and joins at teardown.

CPU1 can also finish an unchanged three-instruction RAM polling lap from
the load, NOP or branch. This checks the live mailbox and both decoded
blocks' code versions. A changed word, changed code or unequal registers
keeps the regular path.

## Scheduling policy

The initial prototype submitted 16 future slices per job. The first
55 MHz comparison was byte-identical but slower (0.80× versus 0.88×).
A short spin before sleeping with four-slice batches reached 0.84×
versus 0.90× locally. That spin was removed. The shipping scheduler
only issues a batch when there is room before the next device deadline
for at least four full slices. There is at most one outstanding job.

The default policy checks reuse after 128 completed jobs and at subsequent
batch boundaries. If fewer than seven eighths of the submitted slots were
committed, the helper exits for that machine. This heuristic uses
commit counts. It does not measure elapsed CPU time. The environment variable
`RF_FM1_DUAL=parallel` retains the same eligibility and validation
rules and disables the reuse cutoff. `RF_FM1_DUAL=serial` disables
CPU0 lookahead. These controls are independent of the stereo mix and
JIT compiler workers. No CPU affinity or system setting is changed.

## CoralFlower 8.0.2

The lab played a fixed four-second score at 55 MHz with 128-frame
requests after startup. All four candidate runs matched the corresponding
0.3.9 WAV bytes, 218,760,000 CPU0 instructions and 125,860,484 CPU1
instructions. All had zero virtual DMA warnings.

| Trial | 0.3.9 | 0.3.10 |
|---|---:|---:|
| Automatic, reference first | 0.88× | 0.88× |
| Automatic, candidate first | 0.87× | 0.87× |
| Forced parallel | 0.89× | 0.85× |
| Serial | 0.88× | 0.89× |

The automatic runs retired the CPU0 worker after 128 jobs, with 375 and
378 accepted slices out of 512. In the forced run, 49,383 of 66,780
predictions were committed (73.9%), representing 50,568,192 CPU0
instructions including startup. There were 2,946 state or RAM conflicts
and 4,279 checks before a result was ready. The serial path can already
resolve the queue wait using arithmetic. A high guest instruction count
here therefore corresponds to very little host CPU work. Moving that
work across cores did not recover the cost of dispatch and validation.

The paced native ABI test used 48 kHz stereo, 256-frame blocks, 28 ms of
buffering, the panel enabled, two isolated notes 2.7 seconds apart and
eight seconds of four-note chords with pitch bend every block. Incomplete
blocks mean the host ran short of samples. DMA warnings come from the
emulated firmware. Timing of later MIDI events can diverge during a
starved run. The synthetic input excludes physical keyboard and audio
interface latency.

| Package and mode in run order | CPU % | Incomplete blocks before stress | During stress | DMA warnings | Callback p99 (µs) |
|---|---:|---:|---:|---:|---:|
| 0.3.9 | 89.5 | 44 | 461 | 56 | 73.2 |
| Automatic | 89.1 | 51 | 424 | 32 | 69.3 |
| Forced parallel | 91.9 | 68 | 490 | 28 | 61.9 |
| Serial | 88.6 | 39 | 516 | 9 | 75.9 |
| Automatic | 88.6 | 51 | 457 | 49 | 215.1 |
| 0.3.9 | 91 | 55 | 533 | 7 | 81.6 |

All six runs produced audio and reported zero dropped MIDI events. Each
had just one usable onset out of two. The measured onsets ranged from
39.31 to 80.04 ms, too few to infer any change in latency. All DMA
warnings occurred during stress. A fast callback can still return an
incomplete buffer when the emulator falls behind.

Forced parallel mode committed 113,349 of 159,564 predicted slices.
During stress the CPU0 worker consumed 221 ms of CPU time on an
eight-second timeline, versus 7,001 ms for the render thread. The worker
was sampled on core 2 at both ends and the renderer on cores 0 and 3.
The two automatic runs retired the worker after 128 jobs each, before
stress. There is no sustained throughput gain in these results. A more
promising target is CPU1's arithmetic inside the DSP loops.

## Firmware regression checks

All 12 firmware images matched 0.3.9 at a common 45 MHz in automatic
mode. The checks compared WAV SHA-256, instruction totals on both CPUs
and the virtual DMA warning count. CoralFlower reached 0.91× versus
0.94× on the reference, with 159 DMA warnings on each build. Lowering
the emulated clock to 45 MHz still misses host deadlines and also
starves the virtual DAC.

The paced test used the [nine tuned profiles](PI4-CORAL.md) and the
same host settings as above. X0X used a kick and its PLAY button.
The table shows the first pass.

| Firmware | MHz | Queue ms | CPU % | Incomplete blocks | DMA warnings | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 89.9 | 3 | 0 | 0 |
| FRASIL | 78 | 26 | 75.6 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 66.1 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 72 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 67.6 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 66.9 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 50.6 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 44 | 0 | 0 | 0 |
| X0X | 55 | 14 | 46.5 | 0 | 0 | 0 |

The strict suite failed because Mutable Dreams returned three incomplete
blocks during stress. Two further runs on 0.3.10 and one on 0.3.9 had
no incomplete blocks, DMA warnings or MIDI drops. All three produced
the same post-ready PCM SHA-256
`f0b185b422286697b12ee74a96a641d79c6baba1e0c1ea87ef28ae92b7739e1d`.
The first failure remains unexplained. No CPU0 jobs were logged during
the three repeats. The Pi reported `get_throttled=0x0` after testing.

## Reproduction

Build the two revisions with the [Pi script](LIVE.md). Follow the
[firmware setup](PI4-JIT.md#reproduce) and keep the reference lab
as `ref`, the candidate as `rf-fm1-lab`, and the extracted archives as
`stock` and `candidate`. Run each test separately. The archive used
for these measurements has SHA-256
`25e1fa4f7c4ac17558987ddb26a1fc04f35431b9f2e08334028839667abb7972`.

~~~sh
export RF_FM1_DUAL_STATS=1
python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coralflower-8.0.2.fwsc
for mode in parallel serial; do
  RF_FM1_DUAL=$mode python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 55 coralflower-8.0.2.fwsc
done
for pair in stock:auto candidate:auto candidate:parallel candidate:serial candidate:auto stock:auto; do
  pkg=${pair%:*}
  mode=${pair#*:}
  RF_FM1_DUAL=$mode python3 bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats CoralFlower
done
python3 compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean "Mutable Dreams" FRASIL AMB-1 "JIANT FM" SLOOP Skiff FMini-1 Felucca X0X
for pkg in candidate stock candidate; do
  RF_FM1_DUAL_STATS=1 python3 -u bench-firmware.py --package "$pkg" --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --pcm-hash "Mutable Dreams" >> dualretry.jsonl 2>> retry.log
done
~~~

`RF_FM1_DUAL_STATS` prints CPU0 totals at machine teardown, including
startup. A late check counts a poll before a reply was ready. Conflicts
count rejected state or RAM validations. Elapsed or unaligned slices
and changed clocks also discard the batch. Committed instruction counts
exclude all discarded work. Thread CPU times from `--thread-stats` cover
the stress interval. Core IDs are snapshots and Linux can migrate threads.

The Pi passed all 110 core tests and nine focused SoC tests. These cover
RAM conflicts, instruction boundaries, timer rollover, code version
changes and the serial fallback. Local release tests passed for the
workspace (11 tests) and the Pi feature (nine plugin tests).
