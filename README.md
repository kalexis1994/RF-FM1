# RF-FM1

RackForge instrument with an import-free WebAssembly processor and optimized
native builds for Windows x64 and Raspberry Pi 4B (Linux aarch64).
Play the built-in Felucca 1.8.5 or select trusted local FM-1 firmware.
PLAY connects the hardware controls and live LCD to the running firmware.
Click the screen or Large LCD to switch to the emulator layout. Engine and
CONFIG show audio settings and latency counters. Flash changes are temporary.
In PLAY, tap the firmware name to switch between authorized files.
Desktop can add several .fwsc files at once. In a browser, use CONFIG
to add a file or restore Felucca. See the
[firmware guide](docs/PANEL.md#firmware-library) before switching.

On SMALL controllers, use the first page for the four firmware knobs
and the second for Select, Algorithm, Presets and Master. The menu links
to the panel buttons, transport and engine settings.

## Raspberry Pi 4B

See [Live audio](docs/LIVE.md) for the Cortex-A72 build and
[Voice and decoder measurements](docs/PI4-VOICES.md) for per-firmware profiles,
audio equivalence tests and real-time results.

## Play in RackForge Desktop

On Windows, RF-FM1 0.3.17 selects tuned defaults for JIANT FM V10.9.26
and CoralFlower 8.0.2. They use a 90 MHz emulated clock and request 16 ms
and 20 ms of audio respectively. Engine shows the effective queue length
when larger host blocks need more headroom. Saved clock settings take precedence.
See [Windows performance](docs/WINDOWS.md) for tests and trade-offs.

The [panel guide](docs/PANEL.md) covers controls, the Core bridge and tests.
On Windows, after preparing an audition, close the earlier Desktop and open
**Start RF-FM1.cmd**. It uses the prepared host and library without rebuilding.
For a new build, use the adjacent RackForge checkout with plugin API 1.12.
Build the embedded web UI and Desktop as described in [Live audio](docs/LIVE.md).
With Desktop closed, run the following in PowerShell 7 from this repository.

```powershell
./tools/audition.ps1
```

The command uses Python 3 via `py` and Git to prepare the optimized emulator
under `target`. It builds RF-FM1 and copies the previously compiled Desktop from
the adjacent RackForge checkout. It picks the newest local Desktop and
Store builds, including debug builds. Pass `-Desktop` and `-Store` to
choose specific executables. The two Windows outputs are always
`dist/RF-FM1.rfplugin` and `dist/rackforge.exe`. Use `-PrepareOnly` to
refresh them without launching Desktop. The test session, audio settings
and the latest logs stay in `target/audition`. Both paths are ignored by
the RF-FM1 repository. Use the launcher to open the isolated test library.
Starting with 0.2.2 the package includes verified Felucca 1.8.5, its
complete upstream source archive, notices and licenses under firmware/.
A new RackForge library needs no separate firmware installation.
Open PLAY, wait for Ready and
play a short note on a MIDI keyboard. Let the sound decay between readings.

## Portable build

Build the portable package with Rust 1.98.0, the `wasm32-unknown-unknown`
target, PowerShell 7 and the adjacent RackForge checkout. Build RackForge
Store first. Run these commands from the RF-FM1 root.

```powershell
./tools/build-portable.ps1
node tools/check-portable.cjs
```

The browser check uses Chrome and the same `target/ui-test` Playwright Core
installation as the panel test. It compares Node and Chrome PCM checksums,
tests the panel snapshot, MIDI, state and encoders, and reports render timing.

Publish `dist/release/RF-FM1-Portable.rfplugin` alongside the native bundle.
Both carry the same firmware and parameter IDs. Install only one variant per
plugin store. The portable processor runs Felucca at 42 MHz by default and
renders directly in host blocks. The native queue setting is retained for
session compatibility. RackForge web 0.1.45 reads the optional LCD snapshot.
Hosts without this extension can still play MIDI and edit the parameters.
Performance depends on hardware, firmware, clock setting and host load.
On the development PC the Chrome and Node tests matched at 44.1 and 48 kHz.
Individual 128-frame calls sometimes exceeded their deadline under load.
These short checks do not establish sustained live performance on other
devices or with other firmware. Prefer the native package where available.

## Native release bundle

Use PowerShell 7 on Windows x64. Build both targets from the same checkout
before packing. The Pi build requires the Rust `aarch64-unknown-linux-gnu`
target. The scripts use the adjacent RackForge checkout for Desktop and Store.

```powershell
./tools/audition.ps1 -PrepareOnly
./tools/build-pi4.ps1
. ./tools/host-tools.ps1
./tools/pack.ps1 -Store (Find-RackForgeExecutable 'rackforge-store') -ReleaseBundle
```

Publish `dist/release/RF-FM1.rfplugin`. It contains both native binaries,
Felucca with its source and notices, and the Windows ABI metadata for
offline checks. Each host reads the running plugin's own parameter defaults.

## Offline render on Windows

Use Rust 1.98.0 and PowerShell 7. From the repository root, run

```powershell
./tools/check-felucca.ps1
```

The script downloads [Felucca 1.8.5](https://github.com/hugelton/Felucca/releases/tag/v1.8.5)
from its author's release on first use. It checks the package SHA-256 before
booting, compares a MIDI audition across 128- and 257-frame blocks, checks
the LCD for nonuniform pixels and verifies a silent control. Add
`-CompareInterpreter` to run a slower CPU reference pass. Results and WAVs
go under a new timestamped directory in `artifacts/` on each run.

To exercise another trusted local firmware, choose an unused WAV path and
a DIN MIDI channel from 1 to 16. Channel 0 suppresses all input. A firmware
may need panel controls or USB and produce silence even when it boots.

```powershell
cargo run --locked --release -p rf-fm1-lab -- firmware/example.fwsc example.wav 128 1 jit
```

The lab accepts packages up to 4 MiB. Only use firmware you trust. The
emulator runs in the lab process. This tool does not connect to a physical
FM-1. Flash changes last for the current process only.

## Development

- `crates/rf-fm1-engine` owns a machine per instance and exposes stereo PCM,
  RGB565 display pixels and timed MIDI input.
- `plugin` owns the native ABI, producer thread, bounded queues and onset meter.
- `package/web/` contains the two PLAY layouts and CONFIG.
- `tools/rf-fm1-lab` measures offline rendering and writes 44.1 kHz, 16-bit WAVs.
- [Performance notes](docs/PERFORMANCE.md) document the reference workload
  and the boundary for live audio.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

## Third-party work

The engine uses [fm1-emu by Joakim Eriksson](https://github.com/joakimeriksson/fm1-emu)
at a pinned Git revision. Its MIT notice is included in [LICENSE.fm1-emu](LICENSE.fm1-emu).
Felucca and other firmware packages retain their authors' licenses. Firmware,
saves, local renders and build products are excluded from Git.
