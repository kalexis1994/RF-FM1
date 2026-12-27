# RF-FM1 on Windows

Close the older Desktop and open **Start RF-FM1.cmd** from this directory's
parent. The launcher runs `dist/rackforge.exe` with the isolated library
in `target/audition`. Repeated builds replace `dist/RF-FM1.rfplugin`
and preserve session settings. The installed copy of RackForge
and its normal plugin store are independent of the audition.

The package includes Felucca. After preparing the audition, run
`./tools/check-core.ps1 -InstallOnly` to check discovery, the factory
preset and the SMALL controller pages without starting audio.

## SMALL controllers

Use the page buttons to switch between K1–K4 and the panel controls.
Turn the encoder to focus a dial, press it to edit, then turn to adjust.
The seven encoder values track controller travel (0–127). Each firmware
decides what the resulting turns do. Read the instrument LCD for the
actual setting. Master uses the FM-1 range of 0–1023.
Changing the engine clock restarts the firmware.

## Firmware library

Open PLAY and click the firmware selector on the top of the chassis. Use **Add files**
to select one or more trusted .fwsc packages (up to 4 MiB each) in Desktop.
Search by name or author, select a row and click **Load**. The progress
indicator follows startup. Switching stops notes and discards unsaved edits.
Wait for Ready before playing. Select Felucca and click **Restore** to return
to the bundled version.

Browser PLAY can load a file already authorized by RackForge. Open CONFIG
to select a new .fwsc file through the host browser or restore Felucca.
File selection and activation are separate. Choosing a file leaves the
current firmware running until you press **Load**.

X0X 1.3.1 can start with an empty 909 pattern. Press the first white key
on the panel to add a kick on step one, then press PLAY. A 36 ms buffer
worked for the short Windows sequencer test.

The library remembers references to local files. Keep the originals in place.
RackForge copies the active selection to the plugin's data directory under
`firmware/active.fwsc`. One firmware runs per instance. Restoring the built-in
version clears that copy and keeps the library. An unreadable or invalid
active file at startup falls back to Felucca.

To reproduce the Windows audition library, build the matching Desktop, close
it and run the following in PowerShell 7 from the repository root.

~~~powershell
./tools/audition.ps1 -PrepareOnly
./tools/setup-library.ps1
~~~

The second command downloads eleven releases from their authors into
`firmware/community`, checks SHA-256 against the pinned catalog, boots each
one without audio devices and registers it in the isolated audition library.
A different library can import those files together with **Add files**.
Only Felucca is distributed in the plugin. The extra files remain local.

The shortlist in `package/web/community.json` is adapted from
[The Firmware Hub](https://thefirmwarehub.com/catalog.json)
([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), ranked by FM-1
installations on 16 December 2026. Each entry credits the firmware author.
The catalog license applies to the metadata. Check the authors' terms for
the individual releases.

## Play

- Wait for the green light. Tap the LCD or the button with four corners
  on the chassis to switch layouts without rebooting. The slider icon opens
  Engine. On narrow screens the icons stay visible without their labels.
  The layout choice is local to the current browser session.
- The selector, display button and Engine each have at least a 48 × 48 CSS
  pixel touch target. RackForge displays the stereo output levels.
- Drag any of the 8 knobs vertically or scroll over one to turn it.
  The Master knob is absolute. The other 7 are relative encoders. Their
  step counts describe movement. Read parameter values on the LCD.
- Play through MIDI or enable the typing keyboard in RackForge settings.
  RackForge handles computer-key notes even when the panel has focus.
  The 27 matrix keys still support pointer and touch. MIDI notes carry
  their own velocity independently of the matrix.
- Right-click any dial, switch or matrix key to open RackForge's MIDI
  link menu. Use Learn, move the controller, then apply the link. Choose
  Trigger for momentary contacts. For a note mapped to a matrix contact,
  consume that note in the link to avoid also playing it through MIDI.
- Use Engine or CONFIG for the buffer target, virtual CPU and diagnostics.
  Restart and clock changes reset the firmware. The Save switch affects
  emulated flash for this session only. The plugin state stores buffer,
  virtual clock, master and velocity. It does not save a firmware dump.
- Engine shows sample rate, block size and MIDI onset under Performance.
  For MIDI onset, use isolated notes from a MIDI keyboard. The built-in
  pads operate the emulated key matrix directly and bypass MIDI.

The hardware layout follows the [FM-1 front view](https://m.media-amazon.com/images/I/71fgwUHLJKL._AC_SL1500_.jpg).
The large display follows [fm1-emu's flat panel](https://github.com/joakimeriksson/fm1-emu/blob/59842cab93571ad73a763165e5e730c0c946f928/crates/fm1-live/src/panel.rs).
Both render the active firmware's LCD. No static screen or product photo is
included in the package.

## Core integration

The optional rackforge_plugin_connect_panel_v1 export connects a worker to
one host-owned mailbox per native instance. A dedicated publisher queries demand,
compresses snapshots and calls the host. The emulator offers one owned
snapshot at up to 30 Hz and skips capture while the publisher is busy. The existing foreground parameter
sync requests the latest frame about every 100 ms. Audio commands only
clone the reader handle. The control side reads the frame and encodes
base64. The host sends panel_frame to the matching iframe when data
changes. Other plugins omit panel_base64. An older host can handle the
parameters but cannot display the live LCD.

Frames have a 49-byte header. Version 1, encoding (0 raw, 1 run length),
41 LED bytes, two reserved bytes and a little-endian u32 key mask precede
240 x 240 RGB565 pixels. Runs store a u16 count then a u16 pixel. The
worker uses raw format for noisy screens. Each packet fits in 128 KiB.
Display publication is nonblocking and the plugin joins the worker before
the host releases the callback context.

| Index | Control |
|---|---|
| 0–11 | Audio settings and read-only counters from the first prototype |
| 12, 13 | Master ADC and key velocity |
| 14–27 | Matrix switches 0–13 |
| 28–54 | Matrix keys 14–40, F3 to G5 |
| 55–68 | Decrement and increment pairs for encoders 0–6 |
| 69 | Restart firmware |
| 70–76 | MIDI link positions for Select, Algorithm, Knob 1–4 and Presets |
| 77 | Startup progress from 0 to 100 percent |
| 78 | Firmware indicator, 0 for factory, 1 for fallback, otherwise a 32-bit SHA-256 prefix |

Each mapped encoder starts at 64 and accepts 0–127. Changes generate
relative turns from the previous controller position. The position is a
session-local input reference, independent of the value shown by the
firmware. Local drags use the original unbounded increment/decrement
controls. Parameter 13 remains available for older saved states.

Contacts are triggers. A bounded queue carries them to the worker,
including mapped events from a process block. Short taps stay down for
at least 40 ms of rendered time so a scan can see them.

## Branding

The schema 3 manifest references three static PNGs in
`package/branding`. They ship with the plugin and do not require a browser
during the build. To refresh them after a panel change, install Playwright
Core as described below and run `node tools/render-branding.cjs` from the
repository root. Set `EDGE_PATH` to override the browser executable.

The offline renderer reuses the panel, its lighting, the wordmark and the
Rackforge Instruments signature. Its export-only stylesheet is
`tools/branding.css`. The LCD shows a phase-modulated wave for the artwork.
RackForge adds the live loading indicator over the splash.

## Case geometry

The shell uses a single circular corner radius per layout, measured against
the instrument width. Both face layers subtract the bevel width to keep the
same arc centers. A fixed overhead view exposes the front and right walls.
The view vector is independent of lighting, so moving the light changes
the highlight and cast shadow while the case keeps its silhouette.

## Panel lighting

Both layouts share the RF-5 light direction. The call to `setPanelLight(315, 40)`
in `package/web/panel.js` sets the bearing clockwise from screen up and the
elevation above the panel. The rim gradient is computed once at startup.
Only the pointer turns. CSS projects each control's height away from the
light and uses inset shadows for recesses and pressed keys. Day and night
change ambient light and glass reflections while preserving this direction.

## Verification

From RF-FM1 in PowerShell 7, after building the host per LIVE.md,
run these separately from other CPU-heavy builds.

~~~powershell
./tools/audition.ps1 -PrepareOnly
./tools/check-core.ps1
py -3 tools/check-panel.py --snapshot artifacts/panel.bin
npm install --prefix target/ui-test --no-audit --no-fund playwright-core@1.66.0
node tools/check-ui.cjs
py -3 tools/latency.py --block 480 --notes 4 --stress 10 --lead 20
~~~

The Core check loads the installed DLL through the same native loader
as Desktop. The probe builds its dependencies from the adjacent RackForge
checkout using Rust 1.98.0 for MSVC. It checks the installed SVG symbols,
both SMALL pages and all eight dial mappings against the DLL.
The Python panel test uses a Python callback on the publisher
to capture frames. A slow callback can skip screen updates. Use the Core probe for
integration timing. The UI test runs headless with mock RackForge messages
and the captured firmware screen. These tests use no MIDI or audio device.
