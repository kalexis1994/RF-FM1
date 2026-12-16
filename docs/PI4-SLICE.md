# RF-FM1 0.3.13 on Raspberry Pi 4B

**CoralFlower still misses real-time deadlines.** Fewer host blocks
ran short, but the 55 MHz chord test showed more virtual DMA misses
and later note onsets. The nine tuned profiles passed one paced test
each. All clock and queue defaults are unchanged.

The reference is [0.3.12](PI4-CHAIN.md), commit `cd925b8`. The tests ran
on 16 December 2026 on a 1.8 GHz Pi 4B with 64-bit Linux. Both native
packages were unpacked into isolated directories. The 0.3.13 Linux ARM64
package has SHA-256
`46145f681796afc0796b31d9535a57e541a46f0ec7d695ffe7c79eed99ed7f93`.

## Where CPU1 returned to the interpreter

A reference profile sampled user CPU time starting 2.3 seconds after
launch at 55 MHz. Generated code on both CPUs accounted for 51.1% of
samples, `run_cpu1_in` for 4.78%, CPU1's `run_stretch` for 2.86% and
its `block_at` for 1.37%. Compiler inlining affects these function
boundaries. Separate diagnostic runs counted CPU1 activity from startup
through the fixed four-second CoralFlower 8.0.2 score.

| CPU1 activity | 0.3.12 | 0.3.13 |
|---|---:|---:|
| Interpreted operations | 3,235,888 | 1,258,168 |
| Guest instructions executed natively | 150,649,696 | 152,641,801 |
| Short fallbacks in partial prefixes | 2,058 | 2,058 |
| Short fallbacks in complete RAM blocks | 51,746 | 12,947 |
| Short fallbacks in paired or special-case flash blocks | 182,867 | 52,900 |
| Short fallbacks in plain flash blocks | 456 | 1 |

A short fallback means the budget was smaller than the compiled prefix
and the runner got zero native instructions. The counts include cases
where it skipped calling the JIT. These fell from 237,127 to 67,906
(71.4%). Interpreted operations fell 61.1%. One decoded operation can
represent two guest instructions. The diagnostic build kept a per-PC
histogram in thread-local storage. All speed and playback tests used
builds without that histogram.

## Changes

* A short CPU1 interval can use the compiled copy with instruction
  boundaries on first entry and on subsequent jumps. This also covers
  blocks in RAM after checking their code version and, when needed,
  comparing their bytes. A distinct marker selects an interior PC probe.
* A glued or reordered pair can run when both halves fit. With one
  tick left the copy returns at the pair head. The interpreter retains
  the split and interrupt rules. The runner skips a redundant native
  call for a single remaining tick at a pair head. Partial prefixes
  and active predication or repeat constructs retain their fallback.
* CPU1 enters the exact budget check from the function prologue.
  Chained jumps bypass the first-entry test. The peripheral flag
  load starts before the polling budget comparison.
* On both CPUs, simple loads and stores check for an early exit only
  on the helper path. An inline RAM or flash access cannot set the
  break flag. A helper that must exit writes back a loaded value even
  when its destination aliases a cached base register. Pairs,
  post-increment, multi-word and read-modify-write instructions keep
  the full checks.

## CoralFlower 8.0.2

At 55 MHz, the four-second lab score after startup used 128-frame
blocks. All four runs produced WAV SHA-256
`79ac8166e8eac8cf2201afaa09601ab4e602e2b59d8c2e9d0f5a5ee80e920977`,
218,760,000 CPU0 instructions, 125,860,484 CPU1 instructions and zero
virtual DMA misses.

| Order | 0.3.12 | 0.3.13 |
|---|---:|---:|
| Reference first | 0.93× | 0.97× |
| Candidate first | 0.89× | 0.96× |

Mean speed rose from 0.91× to 0.965× (6.0% in two pairs). The fastest
run took about 4.12 seconds to render four seconds. There is variation
even on the same build, so the percentage is specific to this run.

### Paced playback

The native host requested 256-frame stereo blocks at 48 kHz with the
panel connected, 55 MHz and a 28 ms queue. Two isolated MIDI notes
2.7 seconds apart preceded eight seconds of four-note chords with
pitch bend on every block. An incomplete block is a callback that ran
short of samples. Consecutive short blocks may belong to a single gap.
The CPU percentage covers worker time during the chords.

| Run | Version | Worker CPU % | Short before chords | During chords | Total | DMA misses | MIDI drops | Onset ms |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | 0.3.12 | 90.6 | 38 | 380 | 418 | 58 | 0 | 41.38 |
| 2 | 0.3.13 | 90.5 | 27 | 362 | 389 | 91 | 0 | 72.52 |
| 3 | 0.3.13 | 90.7 | 32 | 299 | 331 | 64 | 0 | 71.19 |
| 4 | 0.3.12 | 89.8 | 38 | 390 | 428 | 60 | 0 | 42.71 |
| 5 | 0.3.13 | 91.5 | 30 | 295 | 325 | 66 | 0 | 57.85 |
| 6 | 0.3.12 | 89.9 | 38 | 283 | 321 | 26 | 0 | 44.04 |
| 7 | 0.3.12 | 90.6 | 41 | 423 | 464 | 65 | 0 | 48.04 |
| 8 | 0.3.13 | 89.9 | 26 | 324 | 350 | 62 | 0 | 68.52 |

The first four runs averaged 423 incomplete blocks on 0.3.12 and
360 on 0.3.13. A second pass reversed the order. Across all eight
runs those means were 407.75 and 348.75 (14.5% fewer). The ranges
overlap. All runs starved before and during the chords.

The mean virtual DMA warning count **rose** from 52.25 to 70.75.
Only one onset per run passed the meter's isolation and gap checks.
Those attacks were later on 0.3.13 (57.85–72.52 ms versus
41.38–48.04 ms). These are host MIDI event to PCM times. The tests
exclude the keyboard and audio interface. With continuing underruns
and only four usable observations per version, latency under stable
playback remains unknown. Neither version dropped a MIDI event.

### Intermediate virtual clocks

At 45 MHz the lab compared all images. At 48–54 MHz it ran the
candidate once per clock. The 55 MHz results are from the paired runs.

| Virtual MHz | Speed | Virtual DMA misses |
|---:|---:|---:|
| 45 | 0.99× | 159 |
| 48 | 0.97× | 72 |
| 50 | 0.96× | 13 |
| 52 | 0.93× | 2 |
| 53 | 0.94× | 0 |
| 54 | 0.95× | 0 |
| 55 | 0.96–0.97× | 0 |

The two lowest rates without fixed-score misses were also tested with
the same paced MIDI workload on 0.3.13. None of the runs dropped MIDI.

| Run | Virtual MHz | Incomplete blocks | DMA misses | Onset ms |
|---:|---:|---:|---:|---:|
| 1 | 53 | 210 | 81 | 50.96 |
| 2 | 54 | 389 | 57 | 82.60 |
| 3 | 54 | 214 | 17 | 39.10 |
| 4 | 53 | 174 | 80 | 77.62 |

Lower clocks changed the response but did not deliver clean playback.
The 53 MHz runs averaged 192 incomplete blocks and 80.5 DMA misses.
The 54 MHz runs varied from 214 to 389 incomplete blocks. All tested
rates were below real time on the fixed score.

### Host CPU counters

Two additional runs per version at 55 MHz used Linux hardware counters
for the complete lab process, including startup and worker threads.
The order was reference, candidate, candidate, reference. All WAVs
matched the fixed score.

| Mean | 0.3.12 | 0.3.13 | Change |
|---|---:|---:|---:|
| Host instructions | 7.532 billion | 7.185 billion | −4.6% |
| Host cycles | 10.567 billion | 10.200 billion | −3.5% |
| Branch misses | 47.15 million | 44.31 million | −6.0% |

The large reduction in interpreter work affected a small part of total
runtime. The next profile should focus on the paced chord section,
especially how much time CPU0 spends handling peripheral accesses and
how fast the worker can refill the output queue as voices overlap.

## Regression checks

On ARM64, all 120 core tests and 36 selected SoC tests passed. New
cases cover initial entry with every budget through two different
pairs, a pending interrupt, unchanged and modified RAM, a load into
its own base register and a store to watched memory. The linked
pair test now checks both budgets, one too short and one large enough
for the entire pair. On Windows the workspace passed 11 release tests
and the plugin passed nine with its Pi feature.

At a fixed 45 MHz, all 12 firmware images matched the reference WAV
hash, both guest instruction counts and virtual DMA misses. Some images
miss DMA deadlines at this clock. The paced check below uses the nine
tuned defaults and a 256-frame host block. X0X uses a programmed kick
and transport test.

| Firmware | MHz | Queue ms | Worker CPU % | Short blocks | DMA misses | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 88.3 | 0 | 0 | 0 |
| FRASIL | 78 | 26 | 75.2 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 64.1 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 70.4 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 66.0 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 65.3 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 49.8 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 43.9 | 0 | 0 | 0 |
| X0X | 55 | 14 | 46.3 | 0 | 0 | 0 |

All nine produced audio without incomplete blocks, virtual DMA misses
or MIDI drops in this pass. The Pi reported `get_throttled=0x0` after
the tests. These short runs cannot rule out intermittent dropouts.

## Reproduction

Use the [Pi build script](LIVE.md) and the [firmware setup](PI4-JIT.md#reproduce).
Keep the labs from 0.3.12 and 0.3.13 as `ref` and `rf-fm1-lab` and
unpack their packages into `stock` and `candidate`, respectively.
Copy `tools/latency.py`, `tools/bench-firmware.py` and
`tools/compare-jit.py` alongside the labs on the Pi.

To build the ARM64 tests from the same patched tree, use PowerShell
at the plugin root after building the 0.3.13 package.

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
python3 -u compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coral*fwsc > slicecf.jsonl 2> lab.log
for pkg in stock candidate candidate stock; do
 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats CoralFlower >> slicelive.jsonl 2>> workers.log
done
python3 -u compare-jit.py ./ref ./rf-fm1-lab *.fwsc > sliceall.jsonl 2> all.log
python3 -u bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean 'Mutable Dreams' FRASIL AMB-1 'JIANT FM' SLOOP Skiff FMini-1 Felucca X0X > slicelast.jsonl 2> profiles.log
~~~

For the reverse order, the clock sweep, the process counters and the
two lower clocks under chord load, use the following commands in the
same directory.

~~~sh
export RF_FM1_JIT_STATS=1
for pkg in candidate stock stock candidate; do
 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats CoralFlower >> sliceagain.jsonl 2>> workers.log
done
unset RF_FM1_JIT_STATS
set -e
for clock in 48 50 52 53 54; do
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
for mhz in 53 54 54 53; do
  RF_FM1_JIT_STATS=1 python3 -u bench-firmware.py --package candidate --block 256 --notes 2 --interval 2.7 --stress 8 --mhz "$mhz" --lead 28 --thread-stats CoralFlower >> slicealt.jsonl 2>> workers.log
done
~~~

### Repeating the CPU1 count

Use [measure-slices.py](../tools/measure-slices.py) from 0.3.13 for
both prepared trees. The example below assumes both were generated
in the same checkout before and after the upgrade. The diagnostic
override is a separate copy under `target`. Keep the same linker and
Rust flags as for the tests.

~~~powershell
$counts = py -3 tools/measure-slices.py --prepare $pi
$paths = 'paths=["' + $counts + '/fm1-core","' + $counts + '/fm1-soc"]'
cargo build --config $paths --target-dir target/slice-instrument --release --locked --target aarch64-unknown-linux-gnu -p rf-fm1-lab
~~~

Copy the diagnostic lab from
`target/slice-instrument/aarch64-unknown-linux-gnu/release` to the Pi
as `count12` or `count13`. The counters are written to standard error
on thread exit. Run in a fresh directory with the firmware and script.

~~~sh
for lab in count12 count13; do
  "./$lab" coralflower-8.0.2.fwsc "$lab.wav" 128 1 jit 55 2> "$lab.log"
done
cmp count12.wav count13.wav
python3 measure-slices.py --summary count12.log count13.log
~~~
