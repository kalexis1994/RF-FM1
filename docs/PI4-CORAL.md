# RF-FM1 0.3.6 on Raspberry Pi 4B

Measured 16 December 2026 on the same 1.8 GHz Pi 4B as the
[0.3.5 baseline](PI4-JIT.md). RackForge Core stayed running. Tests used
the plugin through the native ABI in a separate temporary directory. The
Linux AArch64 archive has SHA-256
`756a9a3d2d9a62e61ab2c9fa92f072af467de849353278894441eb28c0380753`.

## CoralFlower 8.0.2

**Still below real time.** At 55 MHz, two paired runs in alternating order
both improved from 0.63× to 0.73× real time (+16%). Rendering four seconds
still takes about 5.5 seconds. A longer queue cannot sustain that deficit.
The test rendered the same WAV bytes, 218,760,000 CPU0 instructions,
125,860,484 CPU1 instructions and zero virtual DMA warnings in both builds.
The clock is the emulated CPU rate. At the 45 MHz fallback even the offline
render has virtual DMA warnings.

The paced plugin test held the emulated clock at 55 MHz and the queue
at 28 ms. It sent two notes 2.7 seconds apart and then eight seconds of
four-note chords and pitch bend. Across the whole run, the number of
incomplete blocks fell by 24.6%. Neither run yielded a clean latency sample.
The DMA counter reflects the guest filling its virtual audio buffer.
The host can still run out of samples if emulation takes too long.

| Package | Ready s | Incomplete before stress | Incomplete total | DMA | Dropped MIDI |
|---|---:|---:|---:|---:|---:|
| 0.3.5 | 5.02 | 283 | 986 | 0 | 0 |
| 0.3.6 | 4.66 | 173 | 743 | 0 | 0 |

Two other images also retain the fallback. During tuning Clipper 1.3.1
at 66 MHz and 36 ms produced 6 incomplete blocks and 148 DMA warnings.
OberVave 4.0 at 68 MHz and 28 ms produced 298 incomplete blocks and 13
DMA warnings. Those exploratory runs used intermediate builds and
different stress durations.

## Live profiles

The host requested stereo at 48 kHz in 256-frame blocks with the panel
connected. CPU is combined worker CPU time during stress as a percentage
of one Pi core. MIDI latency measures the first qualifying output sample
relative to the event, including the plugin queue. USB, a physical keyboard,
the audio driver and the DAC are outside this measurement.

The first three rows are new. Each ran three isolated notes spaced 2.7 s
apart and 24 s of four-note chords with pitch bend every block. Each registered
403 attacks in total and 720 panel updates during stress. The remaining
six used two notes and 8 s of stress. X0X used transport with a programmed kick instead.

| Firmware | MHz | Queue ms | Ready s | CPU % | Median onset ms | Gaps | DMA | MIDI drops |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Mutable Dreams 2.5 | 69 | 28 | 5.30 | 87.7 | 55.77 | 0 | 0 | 0 |
| FRASIL 3.5 | 78 | 26 | 4.93 | 77.7 | 231.09 | 0 | 0 | 0 |
| AMB-1 1.3.3 | 90 | 18 | 3.11 | 66.4 | — | 0 | 0 | 0 |
| JIANT FM V10.9.26 | 40 | 32 | 5.36 | 77.1 | 39.02 | 0 | 0 | 0 |
| SLOOP 2.8.5 | 40 | 22 | 3.63 | 67.1 | 35.46 | 0 | 0 | 0 |
| Skiff 2.8 | 52 | 22 | 4.17 | 66.8 | 28.93 | 0 | 0 | 0 |
| FMini-1 2.6.0 | 53 | 16 | 2.59 | 52.5 | 23.09 | 0 | 0 | 0 |
| Felucca 1.8.5 | 42 | 12 | 2.88 | 47 | 20.2 | 0 | 0 | 0 |
| X0X 1.3.1 | 55 | 14 | 2.56 | 48.7 | PLAY 50.98 | 0 | 0 | 0 |

* **Mutable Dreams** produced three qualifying attacks at 58.58, 53.13
  and 55.77 ms. Its CPU load leaves little headroom.
* **FRASIL** produced a quiet signal (peak 0.00241 on a normalized scale).
  Only two of three attacks crossed the 0.001 threshold within the window,
  at 249.44 and 212.75 ms. This includes the patch's attack. Avoid treating
  this as a measurement of engine latency alone.
* **AMB-1** produced signal before any input (peak 0.17685), so the host
  cannot establish keyboard latency with a silence threshold.

Profiles match the complete SHA-256 of each catalog image. The two new
keyboard profiles exercise a chord and a single note while startup audio
is discarded. AMB-1 starts without synthetic notes. Restored parameters
can override the defaults. Windows and the upstream Pi build retain
their existing settings.

## Compiler changes

* The second emulated CPU checks for polling loops by comparing machine
  state at a particular program counter. Several DSP loops contain paired
  instructions. The compiler can now check at a boundary between complete
  pairs and continue in native code. It counts a swapped pair as two guest
  instructions. A stop in the middle of a pair returns to the precise
  runner. The virtual CPUs keep their existing execution order.
* The ARM64 emitter handles signed and unsigned wide multiply, accumulate,
  subtract and immediate pair shifts directly. It preserves aliased source
  operands and updates only the guest carry bit where required. It also
  simplifies immediate shifts, masks, bit extraction, counters and common
  memory increments.
* Each 512 KiB code cache region packs frequently executed paths from the
  beginning and side exits and literals from the end. Branch displacements
  use the final locations. The existing executable memory limit, code
  invalidation and tick checks remain in effect.

The patched core passed 97 tests on the Pi. The added pair test exercises
stops before, inside and after pairs. The differential suite also covers
the new DSP operations with overlapping registers, carry state and shift
counts at and beyond word boundaries. The Rust workspace and the plugin
with `pi4-jit` passed their release tests on Windows.

## Offline regression

Each image rendered the same four-second melody at 45 MHz after two
seconds of discarded audio in both versions. All twelve WAV files were
byte-identical across versions. Both instruction counters and the virtual
DMA count matched per image. The table shows audio seconds per wall
second from one paired run. Small changes may reflect run-to-run variation.
The fixed clock isolates the compiler, so DMA results can differ from
the tuned live profiles above.

| Image | 0.3.5 | 0.3.6 | Change | DMA |
|---|---:|---:|---:|---:|
| amb-1.3.3 | 2.27× | 2.28× | +0% | 400 |
| clipper-1.3.1 | 1.59× | 1.74× | +9% | 187 |
| coralflower-8.0.2 | 0.69× | 0.83× | +20% | 159 |
| felucca-1.8.5 | 2.17× | 2.21× | +2% | 0 |
| fmini-2.6.0 | 2.88× | 3.01× | +4% | 416 |
| frasil-3.5 | 1.78× | 1.83× | +3% | 309 |
| jiant-V10.9.26+3279e2b3 | 1.02× | 1.06× | +4% | 0 |
| mutable-2.5 | 1.53× | 1.52× | -1% | 329 |
| obervave-4.0 | 1.16× | 1.28× | +10% | 287 |
| skiff-2.8 | 1.65× | 1.72× | +4% | 416 |
| sloop-2.8.5 | 1.40× | 1.53× | +9% | 0 |
| x0x-1.3.1 | 2.47× | 2.43× | -2% | 0 |

## Reproduction

Use the [Pi build instructions](LIVE.md) to build commit `b0c99b7` and this
revision separately. Save the former lab as `ref`, the latter as
`rf-fm1-lab`, and extract their packages to `stock` and `new`. Follow the
[core test and firmware setup](PI4-JIT.md#core-regression-suite). Use the
current benchmark scripts and run one workload at a time.

~~~sh
python3 compare-jit.py ./ref ./rf-fm1-lab --mhz 55 --repeat 2 coralflower-8.0.2.fwsc
for pkg in stock new; do
  python3 bench-firmware.py --package "$pkg" --block 256 --notes 2 --interval 2.7 --stress 8 --mhz 55 --lead 28 CoralFlower
done
python3 bench-firmware.py --package new --defaults --block 256 --notes 3 --interval 2.7 --stress 24 --require-clean "Mutable Dreams" FRASIL AMB-1
python3 compare-jit.py ./ref ./rf-fm1-lab *.fwsc
python3 bench-firmware.py --package new --defaults --block 256 --notes 2 --interval 2.7 --stress 8 --require-clean "JIANT FM" SLOOP Skiff FMini-1 Felucca X0X
~~~

`--require-clean` prints every JSON row and exits with an error if any
run has incomplete output blocks, virtual DMA warnings, dropped MIDI or
zero peak during stress. It allows sounds already active at startup.
A passing run covers the tested patch and workload only.
