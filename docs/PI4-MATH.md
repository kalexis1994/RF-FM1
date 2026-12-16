# RF-FM1 0.3.11 on Raspberry Pi 4B

**CoralFlower still misses playback deadlines on this Pi.** The filter
uses less CPU time. The complete instrument remains below real time.

Measured on 16 December 2026 with a 1.8 GHz Pi 4B, 64-bit Linux and
RackForge Core running. The reference is [0.3.10](PI4-DUAL.md),
commit `c5c6097`. Both native plugin packages ran from an isolated
test directory. The 0.3.11 archive has SHA-256
`2d0b9ad469d7a26db0973773c98f168fce41cc90522c06a374903147f9eba0dd`.

## CPU1 arithmetic

A CPU-clock sample profile of the 55 MHz reference score, starting
2.4 seconds after launch, attributed 50.75% of user samples to generated
JIT code across both CPUs. A separate run mapping native addresses to
guest blocks showed the work spread over many short blocks. CPU1's
busiest identified block had 77 samples out of 3,262 mapped to its hot
code. The interpolation and feedback loop had 42.
The two scheduler functions `run_blocks` and `run_cpu1_in` accounted for
5.89% and 5.22% of user samples in the reference profile. The profile includes
loads, branches and scheduling checks inside generated code. Sampling
and diagnostic logging were disabled for the speed comparisons.

* The JIT matches all 26 decoded operations of a filter loop, including
  both halves of a dual-issue pair and the branch back to the first
  instruction. The match uses neither firmware names nor fixed PCs.
  The same code is eligible on either emulated CPU.
* Each iteration interpolates two signed 16-bit samples with an
  eight-bit fraction, truncating toward zero. The two feedback stages
  use wrapping products, arithmetic shifts and separate error residues.
  The store takes the difference before the paired register update.
  Samples run in order because the next one depends on both stages.
* The native path checks source ranges, the phase increment on the
  stack, destination alignment, code watches and overlap before writing.
  It requires a resolved interrupt check and no pending break. A partial
  iteration, an interior probe or a failed guard uses the scalar JIT.
  Batches respect the runner's budget and charge 27 guest instructions
  per frame, up to 32 frames.
* Other blocks can use ARM64 MADD and MSUB for adjacent wrapping
  operations that overwrite the product. The emitter checks the operand
  order and register aliases and retains instruction boundaries for
  probes and pairs. Bit insertion and carry updates use BFI. Shifts,
  min/max, wide accumulators and pointer increments use cached operands.
  A callee-saved register holds the runner's stop PC across linked blocks.

One prototype retained five guest registers across linked blocks and
changed the reference WAV. It was discarded. Moving the probe copies
away from the normal path alone preserved the WAV and produced 0.88×
against 0.89×. That layout was also discarded.

## Isolated filter timing

The opt-in ARM64 test runs a linked block 50,000 times for 31 frames
per call. It restores the same register inputs for each call. The first
frame resolves the interrupt check. The remaining 30 can use the native
filter. The comparison enables the scalar JIT on the same decoded loop.
The timing includes the entry, checks and exit. The test also compares
registers, flags, PC, memory and retired instructions with an interrupt
and at three distinct iteration boundaries.

| Sequence | Scalar first | Native first | Native second | Scalar last |
|---|---:|---:|---:|---:|
| 1, ns/frame | 24.92 | 18.18 | 17.56 | 25.49 |
| 2, ns/frame | 24.69 | 18.64 | 17.95 | 26.04 |

Mean time per filter frame fell from 25.29 to 18.08 ns (28.5% less).
This measures a tight loop with hot data. Each guest output sample can
involve many other blocks.

## CoralFlower 8.0.2

The lab ran the same four-second score at 55 MHz in blocks of 128 frames
after startup. Both comparison orders matched the reference WAV SHA-256
`79ac8166e8eac8cf2201afaa09601ab4e602e2b59d8c2e9d0f5a5ee80e920977`,
218,760,000 CPU0 instructions, 125,860,484 CPU1 instructions and zero
virtual DMA misses.

| Order | 0.3.10 | 0.3.11 |
|---|---:|---:|
| Reference first | 0.87× | 0.90× |
| Candidate first | 0.86× | 0.89× |

Both comparisons improved by about 3.5%. Earlier reference measurements
also reached 0.89×. With only two pairs this small change needs more runs
to separate it from normal variation. Even the best run took approximately
4.44 seconds for four seconds of audio.

Each candidate run reported 77,415 and 78,015 native filter frames on
the two CPUs, including boot. Even a 7 ns saving on each of these frames
would only save about 1 ms. The isolated loop cannot explain the entire
difference. The emitter changes apply to other arithmetic blocks too.

The paced test used the native ABI at 48 kHz stereo with the panel on,
55 MHz, 256-frame requests and a 28 ms queue. It sent two isolated notes
2.7 seconds apart followed by eight seconds of four-note chords and pitch
bend on every block. These tests exclude physical audio and MIDI latency.

| Package in run order | Worker CPU % | Incomplete before stress | During stress | Total | DMA | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| 0.3.10 | 90.6 | 42 | 454 | 496 | 56 | 0 |
| 0.3.11 | 90.2 | 48 | 408 | 456 | 51 | 0 |
| 0.3.11 | 90.5 | 38 | 431 | 469 | 53 | 0 |
| 0.3.10 | 90.8 | 50 | 419 | 469 | 57 | 0 |

The mean number of incomplete host blocks fell from 482.5 to 462.5
(4.1% fewer). The runs overlap at 469 blocks. All four runs missed
deadlines and also reported virtual DMA warnings. Incomplete blocks
count requests that ran short of samples. Consecutive short requests
can belong to the same audible gap. No MIDI drops were reported.
One usable note onset per run is insufficient to compare latency.
The host test measures neither the keyboard nor the audio interface.

A larger queue cannot absorb a sustained shortfall. The nine tuned
profiles and the fallback clock and queue are unchanged. A useful next
measurement is the cost of repeated returns from CPU1 to the scheduler
between short blocks, including the partial blocks at slice boundaries.

### Virtual clock sweep

One additional fixed score per intermediate clock tested whether lowering
the virtual clock could recover enough time. The 45 and 55 MHz rows
come from the comparison runs. Each row uses 0.3.11.

| Emulated MHz | Speed | Virtual DMA misses |
|---:|---:|---:|
| 45 | 0.95× | 159 |
| 48 | 0.92× | 72 |
| 50 | 0.90× | 13 |
| 52 | 0.85× | 2 |
| 54 | 0.88× | 0 |
| 55 | 0.89–0.90× | 0 |

54 MHz was the lowest tested rate with zero DMA misses for this score.
None delivered real-time throughput. Even 55 MHz had DMA misses during
paced chord playback.

## Regression checks

The ARM64 test binary passed all 113 tests. New cases cover the linked
filter versus single-iteration execution, early exit on a pending IRQ,
RAM aliasing, watched words, short windows, operand aliases, subtraction
order and wrapping. The local workspace passed 11 release tests and
the plugin passed nine with the Pi feature.

All 12 images produced the same WAV hashes, instruction totals on both
CPUs and virtual DMA warning counts as the reference at 45 MHz. This
test holds the clock constant across builds. The following paced test
uses each firmware's [tuned defaults](PI4-CORAL.md) instead. X0X plays
a programmed kick. The table records the first pass.

| Firmware | MHz | Queue ms | CPU % | Incomplete blocks | DMA warnings | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 90.9 | 5 | 0 | 0 |
| FRASIL | 78 | 26 | 76.4 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 64.7 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 72.8 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 67.8 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 66.2 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 50.1 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 44.4 | 0 | 0 | 0 |
| X0X | 55 | 14 | 47.3 | 0 | 0 | 0 |

The strict suite failed on Mutable Dreams. Its first five incomplete
blocks occurred before stress. With post-ready PCM hashing enabled,
repeats in candidate, reference, candidate order had 5, 6 and 5
incomplete blocks respectively, all during stress. There were no MIDI
drops or DMA warnings. The three paced PCM hashes differed. At the same
69 MHz a fixed offline score produced identical audio and instruction
totals, with zero DMA misses and speeds of 1.04× on 0.3.10 and 1.06× on
0.3.11. The time-dependent failure affects both versions. Its cause
remains unresolved. The Pi reported `get_throttled=0x0` after testing.

## Reproduction

Build both packages with the [Pi script](LIVE.md). Follow the
[firmware setup](PI4-JIT.md#reproduce), keeping the 0.3.10 and 0.3.11
labs as `ref` and `rf-fm1-lab` and the unpacked packages in `stock`
and `candidate`. Copy `tools/latency.py`, `tools/bench-firmware.py` and
`tools/compare-jit.py` alongside the labs. The Windows packager used here was
`../rackforge/target/rf-fm1-ui/release/rackforge-store.exe`.

To build the ARM64 test binary from the same patched source tree, use
PowerShell at the plugin root after building the package.

~~~powershell
$pi = py -3 tools/prepare-pi-jit.py
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "$PWD/tools/zig-pi4.cmd"
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = '-C target-cpu=cortex-a72'
cargo test --manifest-path "$pi/Cargo.toml" -p fm1-core --release --target aarch64-unknown-linux-gnu --no-run
~~~

Copy the test executable printed by Cargo to the Pi as `math-test`.
Run the following in order, with no other benchmarks in progress.

~~~sh
./math-test --test-threads=3
RF_FM1_FILTER_BENCH=1 ./math-test dsp_filter_matches --nocapture
export RF_FM1_JIT_STATS=1
python3 -u compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coral*fwsc
for pkg in stock candidate candidate stock; do
 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats CoralFlower
done
python3 -u compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 -u bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean 'Mutable Dreams' FRASIL AMB-1 'JIANT FM' SLOOP Skiff FMini-1 Felucca X0X
for pkg in candidate stock candidate; do
  RF_FM1_JIT_STATS=1 python3 -u bench-firmware.py --package "$pkg" --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --pcm-hash "Mutable Dreams" >> mathretry.jsonl 2>> retry.log
done
python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 69 mutable-2.5.fwsc
for clock in 48 50 52 54; do
  ./rf-fm1-lab coralflower-8.0.2.fwsc "sweep-$clock.wav" 128 1 jit "$clock" >> clocks.txt
done
~~~
