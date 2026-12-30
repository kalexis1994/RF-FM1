# RF-FM1 live audio

## Raspberry Pi 4 Model B

See [0.3.15 voice and decoder measurements](PI4-VOICES.md) for the current
CoralFlower results and [0.3.6 firmware profiles](PI4-CORAL.md) for the
nine tuned defaults. See also [0.3.14 CPU0 and audio queue measurements](PI4-QUEUE.md),
[0.3.13 CPU1 slice measurements](PI4-SLICE.md),
[0.3.12 CPU1 JIT measurements](PI4-CHAIN.md),
[0.3.11 DSP arithmetic measurements](PI4-MATH.md),
[0.3.10 concurrent CPU measurements](PI4-DUAL.md),
[0.3.9 parallel DSP measurements](PI4-PARALLEL.md),
[0.3.8 DSP and worker measurements](PI4-DSP.md),
[0.3.7 CPU synchronization results](PI4-SYNC.md),
[0.3.5](PI4-JIT.md), [0.3.4](PI4-PROFILES.md) and [0.3.3](PI4-FIRMWARE.md).

The Pi build script enables the Cortex-A72 JIT changes and tuned defaults.
A fresh instance selects its profile by the full firmware SHA-256.
CoralFlower 8.0.2 has an experimental 54 MHz / 28 ms profile. It plays
and releases a muted note during loading. Dense chords can still cause
dropouts. Other images retain the 20 ms / 45 MHz fallback. Explicit controls or
restored state take precedence. Clock resolution is 1 MHz within the
original 40–240 MHz range.

The Pi build uses the AArch64 JIT and a Cortex-A72 Rust target. The virtual
CPU clock is a speed and fidelity trade-off inside the emulator. It has no
effect on the Pi clock or the requested audio sample rate. Felucca still
renders at 44,100 Hz. Different virtual clocks change MIDI response and can
produce different PCM. At a clock too low for a patch, the firmware can miss
its own DMA deadlines even when the host queue has plenty of data.

### Build from Windows

Use PowerShell 7, Git, Rust with the repository toolchain, Python 3 via py,
and rackforge-store from the adjacent RackForge checkout. The cross build
downloads Zig 0.14.1 into target/zig-tools on first use.

~~~powershell
rustup target add aarch64-unknown-linux-gnu
./tools/build-pi4.ps1
~~~

If several RackForge builds are present, pass `-Store` to select the
matching packager. The 0.3.15 measurements used
`../rackforge/target/rf-fm1-ui/release/rackforge-store.exe`.

The script applies the decoder, ARM64 JIT, DSP and CPU scheduling patches
to local copies of fm1-isa, fm1-core and fm1-soc under the ignored target directory.
Cargo uses these copies for this build only.
Use the optional switch `-UpstreamJit` to rebuild with the original JIT
and 0.3.4 defaults. A plain Cargo build also uses the original core.
Both choices target the same output path.

The script replaces `dist/RF-FM1-linux-aarch64.rfplugin` and leaves
rf-fm1-lab in `target/aarch64-unknown-linux-gnu/release`. It does not
install anything on the target. Copy the archive and `tools/latency.py`
into a test directory on the Pi. The package includes [Felucca 1.8.5](https://github.com/hugelton/Felucca/releases/tag/v1.8.5)
and its matching upstream source and license files. The build checks the
SHA-256 digests and the plugin checks the firmware again at load time.

~~~sh
python3 -m zipfile -e RF-FM1-linux-aarch64.rfplugin unpacked
python3 latency.py --dll ./unpacked/lib/librf_fm1_plugin.so \
  --firmware ./unpacked/firmware/felucca-1.8.5.fwsc --block 256 --notes 6 --stress 60
~~~

When installing through RackForge, use the Linux aarch64 package.
RackForge resolves the firmware from the package. Use one instance for
the initial audition.

## Windows audition

From the adjacent rackforge checkout, build the embedded web app and the
host with native panel support. Use the MSVC toolchain, the Visual Studio
x64 developer environment, LLVM and CPAL_ASIO_DIR pointing to the ASIO SDK.

~~~powershell
pnpm --dir web install --frozen-lockfile
pnpm --dir web build
cargo +1.98.0-x86_64-pc-windows-msvc build --release --locked --target-dir target/rf-fm1-ui -p rackforge-store -p rackforge-desktop
~~~

From RF-FM1, with Desktop closed, run `./tools/audition.ps1` to publish
`dist/rackforge.exe` and `dist/RF-FM1.rfplugin` and launch the test host.
The isolated library at `target/audition` survives rebuilds. Use
`-PrepareOnly` to skip launch. Rebuild Desktop in its own repository
beforehand when its source or embedded web app has changed.
For an ABI-only measurement with the local firmware present, run

~~~powershell
cargo build --release --locked -p rf-fm1-plugin
py -3 tools/latency.py --block 480 --notes 6 --stress 15
~~~

## Measuring

Wait for Ready. The producer discards 4.3 seconds of guest audio, or 5.8
seconds for the five tuned Pi synth profiles. Felucca receives a chord
and pitch bend. On the Pi, Felucca, FMini-1, SLOOP, JIANT FM and Skiff
also exercise a solo note and allow effects tails to decay. X0X on the Pi
enables one step, starts and stops transport and clears the step. Unknown
images receive no synthetic input. Changing the clock restarts the firmware.
Save or release notes before changing it. All MIDI channels map to part one.

The audio callback reads stereo frames from a bounded queue. It wakes
the producer once per block. The producer schedules incoming MIDI at the
requested lead plus its sample offset, renders batches of up to 64 frames,
and parks when the queue is full. The minimum effective target is one
host block. The render worker owns the machine and tracks the source phase.
In the Pi build each queue entry contains two stereo source frames and the
phase. The callback interpolates the output sample while the producer
can emulate the next batch. Other builds queue the interpolated samples.
On ARM64, CPU1 can stay in native code across wide integer additions.
When a slice ends inside a compiled block, eligible flash and validated
RAM blocks run up to the last complete operation or pair that fits.
The interpreter handles a split pair, including its interrupt delay.
The JIT recognizes a fixed-point interpolation and feedback
loop. It processes complete iterations in order after checking the
memory ranges, interrupt state and remaining cycle budget. The optional
stereo mix helpers operate on private copies of guest data.
During eligible queue waits, a CPU0 worker can execute future slices while
the renderer runs CPU1. Shared reads are validated before each commit.
The automatic policy stops speculative work when reuse is low. For
controlled testing, see [CPU scheduling modes](PI4-DUAL.md#scheduling-policy).
A separate worker handles panel compression and publication. At most
one snapshot can be in flight. A slow reader can miss display updates.

- Last MIDI onset measures the time from a note event's frame to either
  channel reaching -60 dBFS. Play one short note and let it decay fully.
  A valid attack needs at least 100 ms of quiet and a response within 500 ms.
- Starved blocks include partial output and silent blocks while refilling.
  Increase the buffer if this rises. Check the host's own XRUN counter too.
- Dropped MIDI reports events lost at the plugin input. DMA misses indicate
  firmware-side starvation. Try a higher virtual clock for DMA misses,
  then check that the producer can still sustain real time.
- Reset counters clears the panel readings without rebooting the instrument.

The probe invokes the native plugin ABI with a paced synthetic MIDI stream.
It checks each isolated onset against the output samples. Stress sends a
new four-note chord every 240 ms and pitch bend every block. Smaller blocks
therefore increase MIDI traffic. Use --lead and --mhz to override defaults.
Exit status is nonzero on detected starvation, missed DMA, MIDI drops,
silence during stress or incomplete onset measurements. Host scheduling
jitter can bunch callbacks and contribute to underruns. These measurements
exclude controller transport, host routing and physical audio I/O.

## Audio baseline before the live panel on 2026-12-16

Raspberry Pi 4 Model B Rev 1.4, Linux aarch64, performance governor,
1.8 GHz, Felucca 1.8.5, one plugin instance and RackForge Core running
separately. These are individual runs at 48 kHz. Stress duration excludes
the isolated notes. The DMA and host counters cover the whole run.

| Clock (MHz) | Frames | Buffer (ms) | Stress (s) | Notes | Median onset (ms) | Starved blocks | DMA misses |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 40 | 128 | 10 | 25 | 424 | 17.21 | 21 | 75 |
| 40 | 256 | 12 | 30 | 504 | 18.90 | 0 | 0 |
| 40 | 256 | 14 | 60 | 1006 | 21.28 | 0 | 0 |
| 40 | 256 | 14 | 60 | 1006 | 21.28 | 13 | 0 |
| 45 | 256 | 16 | 35 | 589 | 23.40 | 0 | 0 |
| 45 | 256 | 20 | 60 | 1006 | 27.11 | 0 | 0 |
| 45 | 256 | 20 | 65 | 1090 | 27.11 | 0 | 0 |
| 50 | 256 | 18 | 25 | 424 | 25.32 | 4 | 0 |
| 50 | 256 | 24 | 14 | 239 | 30.85 | 0 | 0 |

The earlier Linux AArch64 build used 45 MHz and 20 ms to leave some margin
for other work. At 256 frames, 16 ms is worth trying on a lightly loaded
system. The 40 MHz setting showed firmware deadline failures under heavier
MIDI traffic. At 240 MHz the unpaced reference melody rendered at only
0.39x real time on this Pi. The reference Windows configuration uses 240 MHz
and 16 ms. See [Windows profiles](WINDOWS.md) for exceptions. At 480 frames
a Windows test measured 23.51 ms median with no
starvation. Another run at the same settings had 24 starved blocks when
the test host was up to 102 ms late. Results depend
on scheduling, patches and concurrent plugins. Repeat the test on the
target setup before relying on any particular buffer size.
