// Run the same import-free wasm-v1 program in Node and a clean Chrome context.
const fs = require("node:fs");
const path = require("node:path");
const assert = require("node:assert/strict");

function render({ wasm, firmware, rate, frames }) {
  const decode = text => Uint8Array.from(atob(text), ch => ch.charCodeAt(0));
  const module = new WebAssembly.Module(decode(wasm));
  if (WebAssembly.Module.imports(module).length) throw Error("Found host imports");
  const api = new WebAssembly.Instance(module, {}).exports;
  const check = (name, ...args) => {
    const status = api["rackforge_" + name](...args);
    if (status !== 0) throw Error(name + " returned " + status);
  };
  check("initialize");
  const transfer = bytes => new Uint8Array(api.memory.buffer, api.rackforge_transfer_ptr(), bytes.length).set(bytes);
  const data = decode(firmware);
  transfer(new TextEncoder().encode("felucca"));
  check("resource_begin", 7, BigInt(data.length));
  for (let offset = 0; offset < data.length; offset += 32768) {
    const chunk = data.subarray(offset, offset + 32768);
    transfer(chunk);
    check("resource_write", BigInt(offset), chunk.length);
  }
  check("resource_end");
  check("prepare", rate, frames, 0, 2);
  transfer(new TextEncoder().encode("felucca"));
  check("load_preset", 7);
  const event = (note, velocity) => {
    const bytes = new Uint8Array(api.memory.buffer, api.rackforge_midi_ptr(), 8);
    bytes.set([0, 0, 0, 0, velocity ? 144 : 128, note, velocity, 3]);
  };
  const times = [];
  let peak = 0, quiet = 0, start, hash = 2166136261;
  const warmup = Math.ceil(rate / frames);
  for (let i = -warmup; i < warmup * 2; i++) {
    if (i === 0) start = performance.now();
    const note = i === 0 || i === warmup ? 60 : i === 28 || i === warmup + 28 ? 67 : 0;
    if (note) event(note, i >= warmup ? 0 : 100);
    const before = performance.now();
    check("process", frames, 0, 2, note ? 1 : 0, 0);
    if (i >= 0) times.push(performance.now() - before);
    const samples = new Float32Array(api.memory.buffer, api.rackforge_output_ptr(), 2 * frames);
    for (const sample of samples) {
      if (!Number.isFinite(sample)) throw Error("Non-finite output");
      if (i < 0) quiet = Math.max(quiet, Math.abs(sample));
      else peak = Math.max(peak, Math.abs(sample));
      hash = Math.imul(hash ^ Math.round(sample * 32768), 16777619);
    }
  }
  const speed = (2 * warmup * frames * 1000 / rate) / (performance.now() - start);
  const lcd = api.rackforge_panel_snapshot();
  const snapshot = new Uint8Array(api.memory.buffer, api.rackforge_transfer_ptr(), lcd);
  if (lcd <= 53 || snapshot[0] !== 1) throw Error("No LCD image");
  check("set_parameter", 72, 65);
  if (api.rackforge_get_parameter(72) !== 65) throw Error("Encoder mapping");
  const size = api.rackforge_save_state();
  if (size !== 6) throw Error("Unexpected saved state");
  check("load_state", size);
  const misses = api.rackforge_get_parameter(11);
  const dropped = api.rackforge_get_parameter(8);
  if (quiet || peak < 0.001 || misses || dropped) throw Error(JSON.stringify({ quiet, peak, misses, dropped }));
  times.sort((a,b) => a-b);
  return { rate, frames, hash, peak, lcd, misses, dropped, speed,
    p99ms: times[Math.floor(times.length * .99)], budgetMs: frames * 1000 / rate,
    late: times.filter(t => t > frames * 1000 / rate).length, memory: api.memory.buffer.byteLength };
}

async function main() {
  const root = process.argv[2] || "target/portable/package";
  const read = name => fs.readFileSync(path.join(root, name)).toString("base64");
  const options = { wasm: read("component.wasm"), firmware: read("firmware/felucca-1.8.5.fwsc") };
  const { chromium } = require("../target/ui-test/node_modules/playwright-core");
  const browser = await chromium.launch({ channel: "chrome", headless: true });
  try {
    const page = await browser.newPage();
    for (const [rate, frames] of [[44100,128], [48000,128], [48000,257]]) {
      const input = { ...options, rate, frames };
      const baseline = render(input);
      const result = await page.evaluate(render, input);
      console.log({ baseline, chrome: result });
      assert.equal(result.hash, baseline.hash);
    }
  } finally {
    await browser.close();
  }
}
main().catch(error => {console.error(error); process.exitCode = 1;});
