# RF-FM1 0.3.14 on Raspberry Pi 4B

**CoralFlower can render the fixed score faster than real time, but
it still drops audio during paced playback.** The nine tuned profiles
passed their short live checks. CoralFlower retains its fallback
settings. The 55 MHz and 28 ms values below are test overrides.

The reference is [0.3.13](PI4-SLICE.md), commit `3affa08`. Tests ran on
16 December 2026 on a Raspberry Pi 4B Rev 1.4 running 64-bit Linux
with a 1.8 GHz maximum clock. Both packages ran in isolated directories.
The 0.3.14 Linux ARM64 package has SHA-256
`b6c1306d5ead84f13bcd16845e621cd53179b187f58b258b64ea0c9da1eeeb8d`.

## CPU0 and the panel

In a separate diagnostic build, a counter recorded 3,386,143 reads
and as many writes at PA_OUT, 287,343 reads and writes at PH_OUT
and 1,088,122 TIMER4 reads over 550 million emulated cycles at 55 MHz.
The interval includes startup and playing. A separate CPU profile
during chords attributed 5.74% of samples on the render thread to
`run_blocks`, 1.48% to `try_timer_wait`, 1.38% to `pending_irq_for`
and 2.06% to the CPU0 JIT read and write helpers combined. Inlining
affects those boundaries. The package omits the diagnostic counters.

* CPU0 skips interrupt selection when even priority seven cannot
  enter. Sources stay pending. It checks for a known polling loop or
  a decoded NOP before preparing a timer wait.
* PA_OUT and PH_OUT use their existing output latches directly.
  FM-1 writes still account for LED duty at each edge. Tracing and
  other boards retain normal write dispatch.
* The ARM64 compiler recognizes a word store, OR and AND-NOT on the
  same base with the same immediate mask. One bus call handles all
  three writes only for PA_OUT with enough time before the next
  event. Each write still advances to its original cycle. The fallback
  checks each instruction separately, including code invalidation.
  The optimization has no firmware address or PC dependency.

## Audio recovery

After at least 250 ms of uninterrupted output, the Pi callback can
resume when the queue contains half the target or two blocks, whichever
is larger, capped at the full target. At 48 kHz with 256-frame blocks
and 28 ms of lead, that is 672 frames instead of 1,344. An early
repeat underrun requires the full reserve. Startup and reset still wait
for the worker. The producer target, MIDI timestamps and all firmware
defaults are unchanged.

`--gap-stats` groups consecutive incomplete callbacks. Each duration
includes the entire partially filled callback, so it bounds the time
affected from above. A group can include valid audio. Virtual DMA
misses are separate deadlines inside the guest.

## CoralFlower 8.0.2

A fixed four-second score with a 55 MHz virtual clock and 128-frame
blocks produced identical WAVs in both orders. Each run executed
218,760,000 CPU0 instructions and 125,860,484 CPU1 instructions with
zero DMA misses. The WAV SHA-256 was
`79ac8166e8eac8cf2201afaa09601ab4e602e2b59d8c2e9d0f5a5ee80e920977`.

| Order | 0.3.13 | 0.3.14 |
|---|---:|---:|
| Reference first | 0.98× | 1.02× |
| Candidate first | 0.98× | 1.03× |

Mean throughput rose by 4.6% in these pairs. Rendering four seconds
in about 3.9 seconds leaves little room for bursts of work.

### Paced playback

A native test host called the plugin ABI at 48 kHz in 256-frame
stereo blocks with the panel connected. Both packages used 28 ms of
lead and 55 MHz. Two isolated notes spaced 2.7 seconds apart preceded
eight seconds of four-note chords changing every 240 ms. The standard
test sends pitch bend every callback. The second test uses the same
notes with pitch bend disabled. These are simulated MIDI to PCM times.
They exclude the physical keyboard, RackForge host and audio interface.
The onset meter rejects attacks interrupted by a short block.

#### Continuous pitch bend

| Version | Short before chords | Short during chords | Total | Groups | Mean ms | Longest ms | DMA misses | MIDI drops | Valid onset ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.3.13 | 25 | 267 | 292 | 40 | 38.93 | 96.00 | 58 | 0 | 65.85 |
| 0.3.14 | 25 | 317 | 342 | 50 | 36.48 | 69.33 | 10 | 0 | 60.96 |
| 0.3.14 | 20 | 237 | 257 | 38 | 36.07 | 69.33 | 71 | 0 | 39.88 |
| 0.3.13 | 30 | 284 | 314 | 44 | 38.06 | 96.00 | 36 | 0 | 63.19 |

Across the two runs per version, incomplete blocks averaged 303
on the reference and 299.5 on the candidate. During the chords alone
the means were 275.5 and 277. The longest affected group fell from
96 to 69.33 ms, but the mean number of groups rose from 42 to 44.
DMA misses averaged 47 and 40.5 with a wide spread. Only one of two
attacks per run passed the onset checks. These runs do not establish
a reliable reduction in latency or total starvation during chords.

#### Same chords without pitch bend

| Version | Short before chords | Short during chords | Total | Groups | Mean ms | Longest ms | DMA misses | MIDI drops | Valid onset ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.3.14 | 26 | 313 | 339 | 49 | 36.90 | 96.00 | 93 | 0 | 64.96 |
| 0.3.13 | 30 | 358 | 388 | 54 | 38.32 | 96.00 | 86 | 0 | 39.42 |
| 0.3.13 | 31 | 346 | 377 | 52 | 38.67 | 96.00 | 91 | 0 | 63.19 |
| 0.3.14 | 21 | 271 | 292 | 44 | 35.39 | 90.67 | 92 | 0 | 42.29 |

Without bend, the mean short block count fell from 382.5 to 315.5
(17.5%) while mean DMA misses rose from 88.5 to 92.5. Both builds
still ran short during the chords. The dense bend stream is therefore
unnecessary to reproduce the problem. A useful next measurement is
the time spent rendering each burst around voice allocation and
release, alongside guest DMA deadlines and queue depth.

An exploratory 55 MHz build with a silent chord and note warmup
recovered both initial attacks without a short block, but recorded
104 virtual DMA misses during chords. That warmup is excluded from
the package.

## Regression checks

The Pi passed all 121 core tests and 59 selected SoC tests. New
cases exercise the generated pulse, a watched RAM write, the timing
boundary and comparison with individual traced GPIO writes.
Windows passed 11 workspace tests and 11 plugin tests with the Pi
feature. A callback test controls both queue ends to check partial
output, MIDI timing, repeated underruns and an epoch change.

At 45 MHz, all 12 fixed scores matched their reference WAV SHA-256,
guest instruction counts on both CPUs and DMA miss count. Speedups
ranged from 4.9% to 19.6% with a median of 10.5% in one pair per
image. Several images miss DMA deadlines at that clock, including
CoralFlower with 159 misses on both versions. This comparison checks
equivalence. The paced test below uses each tuned profile's own clock
and lead. X0X uses its kick and transport test.

| Firmware | MHz | Queue ms | Worker CPU % | Short blocks | DMA misses | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|
| Mutable Dreams | 69 | 28 | 84.0 | 0 | 0 | 0 |
| FRASIL | 78 | 26 | 71.4 | 0 | 0 | 0 |
| AMB-1 | 90 | 18 | 59.8 | 0 | 0 | 0 |
| JIANT FM | 40 | 32 | 65.8 | 0 | 0 | 0 |
| SLOOP | 40 | 22 | 61.2 | 0 | 0 | 0 |
| Skiff | 52 | 22 | 58.7 | 0 | 0 | 0 |
| FMini-1 | 53 | 16 | 45.5 | 0 | 0 | 0 |
| Felucca | 42 | 12 | 40.0 | 0 | 0 | 0 |
| X0X | 55 | 14 | 41.8 | 0 | 0 | 0 |

All nine produced a signal and passed once. The Pi reported
`get_throttled=0x0` after testing. The short checks cannot rule out
intermittent dropouts.

## Reproduction

Use the [Pi build script](LIVE.md) and the [firmware setup](PI4-JIT.md#reproduce).
Keep the labs from 0.3.13 and 0.3.14 as `ref` and `rf-fm1-lab` and
unpack their packages into `stock` and `candidate`, respectively.
Copy `tools/latency.py`, `tools/bench-firmware.py` and
`tools/compare-jit.py` alongside the labs on the Pi.

To build the ARM64 tests from the same patched tree, use PowerShell
at the plugin root after building the 0.3.14 package.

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
./core-test --test-threads=2
./soc-test --test-threads=2 core_1 cpu1 cpu0_polling concurrent_wait probe stretch panel gpio led timer interrupt irq
export RF_FM1_JIT_STATS=1
python3 -u compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coral*fwsc > queuecf.jsonl 2> lab.log
for pkg in stock candidate candidate stock; do
 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats --gap-stats CoralFlower >> queuelive.jsonl 2>> workers.log
done
python3 -u compare-jit.py ./ref ./rf-fm1-lab *.fwsc > queueall.jsonl 2> all.log
python3 -u bench-firmware.py --package candidate --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean 'Mutable Dreams' FRASIL AMB-1 'JIANT FM' SLOOP Skiff FMini-1 Felucca X0X > queuelast.jsonl 2> profiles.log
for pkg in candidate stock stock candidate; do
 RF_FM1_JIT_STATS=1 python3 -u bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 --thread-stats --gap-stats --no-bend CoralFlower >> queuenobend.jsonl 2>> nobend.log
done
~~~
