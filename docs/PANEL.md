# RF-FM1 0.2.2 on Windows

Close the older Desktop and open **Start RF-FM1.cmd** from this directory's
parent. The launcher runs `dist/rackforge.exe` with the isolated library
in `target/audition`. Repeated builds replace `dist/RF-FM1.rfplugin`
and preserve session settings. The installed copy of RackForge
and its normal plugin store are independent of the audition.

Version 0.2.2 includes Felucca. Earlier packages required an external file
that could disappear when uninstalling the plugin. To check discovery and
preset loading without external firmware without starting the audio engine,
run ./tools/check-core.ps1 -InstallOnly after preparing the audition.

## Play

- Wait for Ready. Click the LCD or Large LCD to switch layouts without
  rebooting. The choice is local to the current browser session.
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
- For MIDI onset, use isolated notes from a MIDI keyboard. The built-in
  pads operate the emulated key matrix directly and bypass MIDI.

The hardware layout follows the [FM-1 front view](https://m.media-amazon.com/images/I/71fgwUHLJKL._AC_SL1500_.jpg).
The large display follows [fm1-emu's flat panel](https://github.com/joakimeriksson/fm1-emu/blob/59842cab93571ad73a763165e5e730c0c946f928/crates/fm1-live/src/panel.rs).
Both render the active Felucca LCD. No static screen or product photo is
included in the package.

## Core integration

The optional rackforge_plugin_connect_panel_v1 export connects a worker to
one host-owned mailbox per native instance. The worker checks demand up to
30 times per second of rendered audio. The existing foreground parameter
sync requests the latest frame about every 100 ms. Audio commands only
clone the reader handle. The control side reads the frame and encodes
base64. The host sends panel_frame to the matching iframe when data
changes. Other plugins omit panel_base64. An older host can handle the
parameters but cannot display the live LCD.

Frames have a 49-byte header. Version 1, encoding (0 raw, 1 run length),
41 LED bytes, two peak bytes and a little-endian u32 key mask precede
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

Each mapped encoder starts at 64 and accepts 0–127. Changes generate
relative turns from the previous controller position. The position is a
session-local input reference, independent of the value shown by the
firmware. Local drags use the original unbounded increment/decrement
controls. Parameter 13 remains available for older saved states.

Contacts are triggers. A bounded queue carries them to the worker,
including mapped events from a process block. Short taps stay down for
at least 40 ms of rendered time so a scan can see them.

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
as Desktop. The Python panel test uses a Python callback on the producer
to capture frames, which can stall that worker. Use the Core probe for
integration timing. The UI test runs headless with mock RackForge messages
and the captured firmware screen. These tests use no MIDI or audio device.
