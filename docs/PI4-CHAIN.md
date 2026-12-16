# RF-FM1 0.3.12 on Raspberry Pi 4B

**CoralFlower 8.0.2 still misses playback deadlines on this Pi.**
The nine tuned profiles passed one paced run each. All clock and
queue defaults are unchanged.

Reference build [0.3.11](PI4-MATH.md), commit `5430548`. The test used
a 1.8 GHz Pi 4B running 64-bit Linux on 16 December 2026. RackForge Core
stayed running. The native host loaded both packages from isolated
directories. The 0.3.12 Linux ARM64 archive has SHA-256
`a1637aaeeac058ab7146bce150a9c7529fcd22adfb92da80a32787c8f36edece`.

## What broke the chains

The diagnostic lab counted calls from the CPU1 runner into generated
code, including startup and the fixed four-second CoralFlower 8.0.2
score at 55 MHz. A direct branch to another compiled block inside one
call counts as part of that call. These counts measure transitions.

| CPU1 counter | 0.3.11 | 0.3.12 |
|---|---:|---:|
| Native entries | 1,073,752 | 585,839 |
| Entries returning zero instructions | 371,394 | 7,764 |
| Returns with a direct branch waiting for a link | 124,125 | 4,863 |
| Returns exactly at the call limit | 25,358 | 103,533 |
| Guest instructions retired in native code | 148,805,454 | 150,649,696 |

There were 45.4% fewer native entries. Of the reference calls returning
zero, 363,630 could never fit their first compiled prefix. Another
bottleneck was a carry-producing addition at guest PC `0x020447f4`.
It accounted for 119,286 returns with an unresolved direct branch.
The JIT stopped before the addition because the next instruction read
its carry. The target had no compiled body for the caller to link to.

The counts came from separate diagnostic builds with a temporary
thread-local histogram around `jit::run`. They classify returns by the
instruction count, slot pointer, interrupt result and scheduling state.
The speed tests and package omit the histogram. The diagnostic
WAVs matched the reference too.

## Changes

* When CPU1's remaining instruction budget cannot fit its first prefix,
  the runner goes directly to the interpreter. A linked call already
  in progress can finish a short tail in the native probe copy. This is
  limited to complete, immutable flash blocks with one instruction per
  decoded operation, no pairs and no careful operations. It stops before
  the first instruction that would exceed the budget.
* ARM64 ADDS, SUBS, ADCS and SBCS preserve the guest carry and no-borrow
  convention. An adjacent low and high half can pass carry directly in
  CPU flags. If a probe can stop between them or another instruction
  intervenes, the JIT saves the four guest flags and restores the carry
  before the high half. The matcher excludes dual-issue heads, and an
  earlier multiply cannot absorb a live flag producer.
* A linked block in a polling stretch already needs a full block of
  headroom. That check now covers the instruction count too. A stop in
  flash can enter the probe copy directly. RAM code still validates its
  version first. At a 32-operation decode boundary in flash, the copy
  hands control back at the interior stop so the runner can start the
  next block at the correct PC. Peripheral exits, interrupts and the
  interleaving of CPU0 and CPU1 retain the original scheduling limits.

## CoralFlower 8.0.2

The lab ran a fixed four-second score at 55 MHz in 128-frame blocks.
In both orders, both builds produced the same WAV SHA-256
`79ac8166e8eac8cf2201afaa09601ab4e602e2b59d8c2e9d0f5a5ee80e920977`,
218,760,000 CPU0 instructions, 125,860,484 CPU1 instructions and zero
virtual DMA misses.

| Order | 0.3.11 | 0.3.12 |
|---|---:|---:|
| Reference first | 0.87× | 0.93× |
| Candidate first | 0.89× | 0.92× |

Mean throughput rose from 0.88× to 0.925× (about 5% in these two pairs).
The fastest run needed about 4.30 seconds to generate four seconds of
audio. The number of guest instructions per native CPU1 entry rose
from 139 to 257. Skipping calls that cannot fit the first prefix still
leaves the interpreter doing that work.

### Paced playback

The native plugin ABI ran at 48 kHz stereo with the panel connected,
55 MHz, 256-frame callbacks and a 28 ms queue. The host sent two
isolated notes 2.7 seconds apart, followed by eight seconds of four-note
chords with pitch bend on every block. This test excludes physical
MIDI and audio hardware.

| Package in order | Worker CPU % | Incomplete before stress | During stress | Total | DMA misses | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| 0.3.11 | 89.0 | 54 | 505 | 559 | 79 | 0 |
| 0.3.12 | 91.0 | 36 | 437 | 473 | 74 | 0 |
| 0.3.12 | 89.6 | 43 | 376 | 419 | 48 | 0 |
| 0.3.11 | 91.0 | 44 | 500 | 544 | 7 | 0 |

The mean fell from 551.5 to 446 incomplete blocks (19.1% fewer).
A block counts once if the callback runs short of samples. Consecutive
blocks can belong to one audible dropout. All runs ran short even
before the chords. The virtual DMA misses occurred during stress
and varied widely. The new version still misses playback deadlines.
Each run had just one usable note onset. With only two runs per
package and ongoing starvation, these measurements cannot establish
a latency improvement.

### Virtual clock sweep

The intermediate rates use one fixed score each with 0.3.12.
The endpoint results are from the comparisons above and the 45 MHz
regression check below.

| Emulated MHz | Speed | Virtual DMA misses |
|---:|---:|---:|
| 45 | 0.96× | 159 |
| 48 | 0.91× | 72 |
| 50 | 0.90× | 13 |
| 52 | 0.90× | 2 |
| 54 | 0.91× | 0 |
| 55 | 0.92–0.93× | 0 |

No tested rate reached real time. At 54 MHz and 55 MHz the fixed
score had no virtual DMA misses, but even 55 MHz missed deadlines
in the paced chord test. Increasing the queue can cover brief
variations only. A sustained deficit will drain it.

### Host CPU counters

A separate set of four runs at 55 MHz measured user-mode hardware
counters with `perf stat` in reference, candidate, candidate, reference
order. The averages include startup and all lab threads. All four WAVs
matched byte for byte. The Pi reported `get_throttled=0x0` after the runs.

| Mean for the full process | 0.3.11 | 0.3.12 | Change |
|---|---:|---:|---:|
| Host instructions | 7.893 billion | 7.532 billion | −4.6% |
| Host cycles | 10.953 billion | 10.608 billion | −3.1% |
| Branch misses | 51.73 million | 47.24 million | −8.7% |

The smaller change in total cycles puts the CPU1 entry counts in
perspective. The next useful measurement is a breakdown of time in
the interpreter near slice boundaries versus time inside linked native
blocks during the chords. The entry counters alone cannot distinguish
those costs.

## Regression checks

All 117 ARM64 core tests and 36 selected SoC tests passed on the Pi.
The four new cases compare arithmetic and flags against the interpreter,
observe carry at an interior stop, exercise budgets from 0 to 32 and
check exits at dual-issue and peripheral boundaries. Windows passed
11 release workspace tests and nine plugin tests with the Pi feature.

The fixed 45 MHz comparison produced identical WAV hashes, instruction
counts on both CPUs and virtual DMA counts for all 12 images. Some
firmwares miss DMA deadlines at that clock. For the paced test below,
each firmware used its tuned defaults with the same 256-frame host
requests. X0X used its pattern and transport test.

| Firmware | MHz | Queue ms | Worker CPU % | Incomplete blocks | DMA misses | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 92.1 | 0 | 0 | 0 |
| FRASIL | 78 | 26 | 76.7 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 65.5 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 73.0 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 68.0 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 67.1 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 49.9 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 44.9 | 0 | 0 | 0 |
| X0X | 55 | 14 | 48.1 | 0 | 0 | 0 |

All nine emitted audio and passed the strict check. This was one
pass per profile. Mutable Dreams had intermittent incomplete blocks
in [earlier tests](PI4-MATH.md#regression-checks), so a clean pass
does not establish that the issue has been resolved.

## Reproduction

Use the [Pi build script](LIVE.md) and the [firmware setup](PI4-JIT.md#reproduce).
Keep the labs from 0.3.11 and 0.3.12 as `ref` and `rf-fm1-lab` and
unpack their packages into `stock` and `candidate`, respectively.
Copy `tools/latency.py`, `tools/bench-firmware.py` and
`tools/compare-jit.py` alongside the labs on the Pi.

To build the ARM64 tests from the same patched tree, use PowerShell
at the plugin root after building the 0.3.12 package.

~~~powershell
$pi = py -3 tools/prepare-pi-jit.py
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "$PWD/tools/zig-pi4.cmd"
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = '-C target-cpu=cortex-a72'
cargo test --manifest-path "$pi/Cargo.toml" -p fm1-core -p fm1-soc --release --target aarch64-unknown-linux-gnu --no-run
~~~

Copy the two ARM64 test binaries to the Pi as `core-test` and `soc-test`.
Run the following commands in order in a fresh directory containing
the binaries, unpacked packages, scripts and firmware images.

~~~sh
./core-test --test-threads=3
./soc-test --test-threads=2 core_1 cpu1 cpu0_polling concurrent_wait probe stretch
export RF_FM1_JIT_STATS=1
python3 -u compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coral*fwsc > chaincf.jsonl 2> lab.log
for pkg in stock candidate candidate stock; do
 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats CoralFlower >> chainlive.jsonl 2>> workers.log
done
python3 -u compare-jit.py ./ref ./rf-fm1-lab *.fwsc > chainall.jsonl 2> all.log
python3 -u bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean 'Mutable Dreams' FRASIL AMB-1 'JIANT FM' SLOOP Skiff FMini-1 Felucca X0X > chainlast.jsonl 2> profiles.log
~~~

Run the intermediate clocks and the separate hardware counter study
with diagnostic logging off.

~~~sh
unset RF_FM1_JIT_STATS
set -e
for clock in 48 50 52 54; do
  ./rf-fm1-lab coralflower-8.0.2.fwsc "sweep-$clock.wav" 128 1 jit "$clock" >> clocks.txt
done
grep -E "render_speed|clock_mhz" clocks.txt
vcgencmd get_throttled
index=0
for lab in ref rf-fm1-lab rf-fm1-lab ref; do
 index=$((index+1))
 LC_ALL=C perf stat -x, -e cycles:u,instructions:u,branch-misses:u -o stats-$lab.log --append -- "./$lab" coralflower-8.0.2.fwsc sample-$index.wav 128 1 jit 55 >> stats-$lab.txt
 if [ ! -f ref55.wav ]; then cp sample-$index.wav ref55.wav; fi
 cmp ref55.wav sample-$index.wav
done
cat stats-*.log
vcgencmd get_throttled
~~~
