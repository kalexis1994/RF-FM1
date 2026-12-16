# RF-FM1 0.3.15 on Raspberry Pi 4B

**CoralFlower still falls behind on sustained four-note chords.**
At 55 MHz the mean peak render time fell by 65.9% in two fixed
chord comparisons, but average throughput was only 0.83×. The
new 54 MHz profile is experimental. The other nine tuned profiles
passed their paced checks.

Measurements on 16 December 2026 used a Raspberry Pi 4B running
64-bit Linux. The reference is [0.3.14](PI4-QUEUE.md), commit
`a9f6f15`. Both packages ran in isolated directories. The 0.3.15
Linux ARM64 archive has SHA-256
`fc398794fb864a14f9c64fa2a4f718504ac4bb00d30cf47fd9a6db863e4ba469`.

## What happened at note boundaries

A diagnostic build buffered render timestamps, MIDI edges, queue fill,
guest instruction counters, block counts and DMA misses on the producer.
The first note reached the renderer 382 ms into the output stream. The
burst at 389 ms encountered 437 new blocks across the two guest CPUs.
It took 53.7 ms, up from 19.3 ms two bursts earlier. A later burst
during chords encountered 411 new blocks and took 46.4 ms. Sampling
the renderer with Linux perf identified `fm1_isa::decode_win` as a
major cost during both spikes. Once the voices were active, long
stretches still cost more than 200 ms per 200 ms of audio even with
few new blocks. These are different problems.

The decoder previously scanned up to 2,916 generated classes on a
cache miss. The Pi build now indexes bits 4 through 15 of the first
halfword once. Each class appears in every compatible bucket in the
original order. The 4,096 buckets hold 11,010 entries in total. Full
mask checks, floating point precedence, sample tiebreaks, aliases and
fallback behavior stay in place. The immutable index replaces a
per-thread hash table that grew as new windows were fetched.

With just the index, the diagnostic burst at 389 ms took 21.1 ms with
the same 437 new blocks and identical guest instruction counts. The
largest later burst took 20.4 ms. These are individual observations
from instrumented builds. The release omits the trace code.

Summing the work of bursts starting within 480 host frames of each
MIDI edge gave the following results. Bursts can cross the end of
the 10 ms window. The renderer saw two single notes per run and 27
versus 31 distinct four-note attacks. During starvation several host
events can arrive together. The windows measure work near the events,
not the isolated cost of a firmware routine.

| Diagnostic window | 0.3.14 | Decoder index only |
|---|---:|---:|
| First isolated attack | 79.23 ms | 31.07 ms |
| First isolated release | 12.60 ms | 12.31 ms |
| Median four-note attack | 12.29 ms | 12.86 ms |
| Median four-note release | 13.42 ms | 13.29 ms |

The gain is concentrated in the first attack. Repeated voice changes
remain too expensive to sustain the requested output rate.

### CoralFlower 8.0.2 startup

The Pi profile matches the full firmware SHA-256. At 1.60 seconds of
guest time it plays one muted middle C and releases it at 1.78 seconds.
The existing loading phase discards audio until 4.30 seconds. It
does not move the pitch wheel. A three-chord startup experiment left
an audible tail and DMA misses and was discarded.
An experiment with a different layout for CPU1 native code also
increased incomplete blocks in the paced trial and is excluded.

With one muted note and 28 ms of lead, exploratory runs at 53, 54
and 55 MHz delivered both initial notes with zero incomplete blocks
before chords. The chord sections had 89, 149 and 243 incomplete
blocks and 84, 17 and 74 guest DMA misses respectively. The 54 MHz
setting is an experimental compromise. Both the virtual clock and
the warmup affect firmware state and can change the sound. Existing
sessions retain their saved clock and lead.

## Fixed scores

The lab renders four seconds at 44.1 kHz with 128-frame blocks after
two seconds of boot audio. It uses the same MIDI messages at the same
guest times, bypassing plugin warmup and queue recovery. The new
`chords` score starts at 100 ms, plays 16 four-note chords at 240 ms
intervals and releases each chord 11 ms before the next. Neither
score uses pitch bend. Both versions rendered the same WAV bytes,
instruction counts on both CPUs and virtual DMA miss counts per score
and clock. Each row below is one pair. The second pair reverses order.

| Score | MHz | 0.3.14 speed | 0.3.15 speed | Old max ms | New max ms | Old p99 ms | New p99 ms | DMA each |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| notes | 55 | 1.01× | 1.07× | 60.976 | 15.273 | 5.969 | 4.785 | 0 |
| notes | 55 | 0.99× | 1.02× | 61.218 | 16.335 | 5.932 | 5.240 | 0 |
| chords | 55 | 0.82× | 0.83× | 63.558 | 22.156 | 5.464 | 5.640 | 56 |
| chords | 55 | 0.83× | 0.83× | 60.525 | 20.147 | 5.842 | 5.678 | 56 |
| chords | 54 | 0.81× | 0.85× | 54.650 | 16.239 | 6.809 | 5.283 | 69 |

At 55 MHz the mean of the two maxima fell 74.1% for notes and
65.9% for chords. Sustained chords still need about 20% higher
throughput at 55 MHz just to reach real time. Faster host execution
alone cannot remove guest DMA misses that also occur offline.

A separate profile mapped 14,205 of 28,386 render-thread samples to
the main sections of generated code during a 10-second chord test.
Of those, 7,411 mapped to CPU1 and 6,794 to CPU0. Three CPU1 code
pages beginning at 0x0200d000, 0x0200e000 and 0x02043000 accounted
for 5,325 samples. Those pages are candidates for profiling sustained
voice work. The production decoder has no address-specific shortcuts.

## Paced plugin playback

The test host requests 256-frame stereo blocks at 48 kHz with the
panel active. Two single notes spaced 2.7 seconds apart precede eight
seconds of four-note chords every 240 ms and pitch bend on each block.
A group spans consecutive incomplete callbacks, including any samples
they did deliver. Its duration is an upper bound on affected audio.
Onsets measure synthetic MIDI to PCM and exclude the physical keyboard,
RackForge host and sound card. An intervening short block disqualifies
an onset.

### Both at 55 MHz and 28 ms

| Version | Short before chords | Short during chords | Total | Groups | Mean ms | Longest ms | DMA misses | MIDI drops | Valid onset ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.3.14 | 21 | 104 | 125 | 24 | 27.78 | 80.00 | 16 | 0 | 42.29 |
| 0.3.15 | 0 | 210 | 210 | 34 | 32.94 | 42.67 | 71 | 0 | 67.17, 62.00 |
| 0.3.15 | 0 | 247 | 247 | 40 | 32.93 | 48.00 | 75 | 0 | 67.17, 62.00 |
| 0.3.14 | 19 | 300 | 319 | 48 | 35.44 | 69.33 | 98 | 0 | 43.25 |

The new profile cleared the gaps before chords. Both attacks per
run passed the onset check, compared with one on the reference.
The longest affected group in these runs fell from 80 to 48 ms.
The total number of incomplete blocks averaged 222 and 228.5,
respectively. These results do not establish a reduction in total
starvation or onset latency.

### Fresh instances

The 0.3.14 fallback used 45 MHz and 20 ms. The 0.3.15 profile uses
54 MHz and 28 ms. This comparison includes the changed clock,
additional lead and silent note, along with the indexed decoder.

| Version | Short before chords | Short during chords | Total | Groups | Mean ms | Longest ms | DMA misses | MIDI drops | Valid onset ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.3.15 | 5 | 98 | 103 | 22 | 24.97 | 42.67 | 16 | 0 | 44.73, 48.27 |
| 0.3.14 | 25 | 104 | 129 | 18 | 38.22 | 218.67 | 610 | 0 | — |
| 0.3.14 | 20 | 162 | 182 | 31 | 31.31 | 218.67 | 555 | 0 | — |
| 0.3.15 | 0 | 133 | 133 | 27 | 26.27 | 42.67 | 17 | 0 | 81.67, 38.79 |

The mean incomplete block count fell from 155.5 to 118 (24.1%).
Mean virtual DMA misses fell from 582.5 to 16.5 (97.2%). The old
build already missed 199 and 200 guest deadlines before chords.
The candidate had no guest misses before chords but did run short
in five callbacks during the first lead-in. All four candidate onsets
qualified, spanning 38.79 to 81.67 ms. No reference onset passed
the checks. This does not quantify a latency improvement.

## Regression checks

The Pi passed 12 decoder tests, 121 core tests and 59 selected SoC
tests. The index tests check the complete ordered list for every
bucket and compare indexed and linear results for the instruction
samples plus all 65,536 first halfwords with a common suffix.
Windows passed 11 release workspace tests and 11 plugin tests with
the Pi feature, including the exact SHA and fallback checks.

All 12 images matched the 0.3.14 WAV hash, both guest instruction
counts and the DMA miss count at a common 45 MHz. The maximum
block time fell in all 12 pairs. These are single observations per
image. A common clock checks equivalence but can be too low for
the firmware.

| Image | Old max ms | New max ms | Old speed | New speed | DMA each |
|---|---:|---:|---:|---:|---:|
| amb-1.3.3 | 8.136 | 4.267 | 2.63× | 2.65× | 400 |
| clipper-1.3.1 | 53.834 | 16.072 | 1.85× | 1.99× | 187 |
| coralflower-8.0.2 | 40.977 | 16.685 | 1.05× | 1.05× | 159 |
| felucca-1.8.5 | 35.696 | 9.791 | 2.66× | 2.68× | 0 |
| fmini-2.6.0 | 42.684 | 12.030 | 3.68× | 3.91× | 416 |
| frasil-3.5 | 32.030 | 12.030 | 2.07× | 2.20× | 309 |
| jiant-V10.9.26+3279e2b3 | 65.392 | 17.074 | 1.27× | 1.32× | 0 |
| mutable-2.5 | 50.321 | 13.225 | 1.58× | 1.71× | 329 |
| obervave-4.0 | 34.412 | 18.599 | 1.41× | 1.47× | 287 |
| skiff-2.8 | 45.240 | 11.297 | 1.96× | 2.00× | 416 |
| sloop-2.8.5 | 34.285 | 10.102 | 1.65× | 1.73× | 0 |
| x0x-1.3.1 | 7.380 | 5.381 | 3.20× | 3.24× | 0 |

### Other tuned profiles

Each test uses the profile's clock and queue at 48 kHz with the
panel connected and 256-frame host blocks. X0X uses the kick and
transport check.

| Firmware | MHz | Queue ms | Worker CPU % | Short blocks | DMA misses | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 84.2 | 0 | 0 | 0 |
| FRASIL | 78 | 26 | 71.3 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 59.9 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 66.0 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 61.2 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 60.4 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 45.2 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 40.0 | 0 | 0 | 0 |
| X0X | 55 | 14 | 41.8 | 0 | 0 | 0 |

All nine produced audio with no incomplete blocks, DMA misses or MIDI
drops in this pass. The Pi reported `get_throttled=0x0`. Short checks
cannot rule out intermittent dropouts.

## Reproduction

Use the [Pi build instructions](LIVE.md) and [firmware setup](PI4-JIT.md#reproduce).
Keep the lab and unpacked archive from 0.3.14 as `ref` and `stock`.
Use `rf-fm1-lab` and `candidate` for 0.3.15. Copy `tools/compare-jit.py`,
`tools/bench-firmware.py` and `tools/latency.py` into the Pi test directory.
The original lab only understands the notes score. To compare chords,
use the new lab source with the 0.3.14 emulator tree. Save that lab as
`ref-chords` before building the new package.

From the 0.3.15 root in PowerShell, set `$old` to the relative path
previously printed by the 0.3.14 preparation script in the same checkout.

~~~powershell
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "$PWD/tools/zig-pi4.cmd"
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = '-C target-cpu=cortex-a72'
$overrides = 'paths=["' + $old + '/fm1-core","' + $old + '/fm1-soc"]'
cargo build --config $overrides --locked --release --target aarch64-unknown-linux-gnu -p rf-fm1-lab
Copy-Item target/aarch64-unknown-linux-gnu/release/rf-fm1-lab target/ref-chords
$pi = py -3 tools/prepare-pi-jit.py
cargo test --manifest-path "$pi/Cargo.toml" -p fm1-isa -p fm1-core -p fm1-soc --release --target aarch64-unknown-linux-gnu --no-run
~~~

Copy the ARM64 test executables as `isa-test`, `core-test` and
`soc-test`. Run in a fresh test directory on the Pi. The two diagnostic
traces above were taken with temporary instrumentation. The following
commands reproduce the release checks.

~~~sh
./isa-test --test-threads=2
./core-test --test-threads=2
./soc-test --test-threads=2 core_1 cpu1 cpu0_polling concurrent_wait probe stretch panel gpio led timer interrupt irq
export RF_FM1_JIT_STATS=1
python3 -u compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coral*fwsc > voicescf.jsonl 2> lab.log
python3 -u compare-jit.py ./ref-chords ./rf-fm1-lab --mhz 55 --score chords --repeat 2 coral*fwsc > voiceschords.jsonl 2>> lab.log
for pkg in stock candidate candidate stock; do
 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats --gap-stats CoralFlower >> voiceslive.jsonl 2>> workers.log
done
python3 -u compare-jit.py ./ref-chords ./rf-fm1-lab --mhz 54 --score chords coral*fwsc > voices54.jsonl 2>> lab.log
for pkg in candidate stock stock candidate; do
 python3 -u bench-firmware.py --package "$pkg" --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --gap-stats CoralFlower >> voicesdefault.jsonl 2>> workers.log
done
python3 -u compare-jit.py ./ref ./rf-fm1-lab *.fwsc > voicesall.jsonl 2> all.log
python3 -u bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean 'Mutable Dreams' FRASIL AMB-1 'JIANT FM' SLOOP Skiff FMini-1 Felucca X0X > voiceslast.jsonl 2> profiles.log
unset RF_FM1_JIT_STATS
vcgencmd get_throttled
~~~
