const { chromium } = require("../target/ui-test/node_modules/playwright-core"),
  fs = require("fs"),
  assert = require("node:assert/strict");
const frame = fs.readFileSync("artifacts/panel.playing.bin").toString("base64");
// Mock only RackForge messaging. The LCD data comes from check-panel.py.
const mock =
  '<!doctype html><style>*{margin:0;border:0}iframe{width:100vw;height:100vh;display:block}</style><script>const values=[16,0,0,0,0,48000,480,1,0,16,240,0,900,100,...Array(56).fill(0),...Array(7).fill(64)]; const events=[];addEventListener("message",e=>{const m=e.data,reply=msg=>e.source.postMessage({protocol:m.protocol,...msg},e.origin);if(m.kind==="ready")reply({kind:"context",surface:location.search?"config":"play",host:{lighting:"night"}});if(m.kind!=="request")return;if(m.method==="plugin.parameters")return reply({kind:"response",ok:true,request_id:m.request_id,result:{values:values.map((value,index)=>({value,index})),panel_base64:"' +
  frame +
  '"}});events.push([m.params.parameter_index,m.params.value]);reply({kind:"response",ok:true,request_id:m.request_id,result:{value:m.params.value}})})</script><iframe src="/play.html"></iframe>';

async function checkLight(frame) {
  await frame.evaluate(() => {
    const dial = document.querySelector('[data-id="master"]');
    const style = (selector) =>
      getComputedStyle(document.querySelector(selector));
    const snapshot = () => [
      style(".rotary").boxShadow,
      style(".rotary").transform,
      style(".cap").backgroundImage,
      style(".cap").transform,
    ];
    const check = (ok, message) => {
      if (!ok) throw new Error(message);
    };
    // The last layer is the projected shadow for raised parts and an inset for recesses.
    function projection(selector, inset = false) {
      const layer = style(selector)
        .boxShadow.split(/, (?![^()]*\))/)
        .at(-1);
      check(
        layer.includes("inset") === inset,
        "Unexpected relief on " + selector,
      );
      const lengths = layer.match(/-?[\d.]+px/g);
      check(lengths?.length >= 2, "Missing shadow on " + selector);
      return lengths.slice(0, 2).map(parseFloat);
    }
    check(
      !document.querySelector("#velocity,#vel,#shortcuts,#help"),
      "Obsolete controls",
    );
    const targets = document.querySelectorAll(
      "[data-rackforge-parameter-index]",
    );
    check(targets.length === 49, "Missing MIDI Learn targets");
    const indices = new Set();
    for (const target of targets) {
      const { id, key, rackforgeParameterIndex } = target.dataset;
      const expected =
        key !== undefined
          ? 14 + Number(key)
          : id === "master"
            ? 12
            : 70 + Number(id);
      check(+rackforgeParameterIndex === expected, "Incorrect link target");
      indices.add(expected);
    }
    check(indices.size === 49, "Duplicate MIDI Learn target");
    const original = snapshot();
    const marker = style(".pointer").transform;
    const angle = dial.style.getPropertyValue("--angle");
    dial.style.setProperty("--angle", "-90deg");
    check(style(".pointer").transform !== marker, "Pointer did not turn");
    check(
      snapshot().every((v, i) => v === original[i]),
      "Lighting rotated with the dial",
    );
    dial.style.setProperty("--angle", angle);
    check(original[2].includes("conic-gradient"), "Missing machined rim");
    const [x, y] = projection(".rotary");
    check(
      x > 0 && Math.abs(x - y) < 0.01,
      "Expected a shadow to the lower right",
    );
    for (const selector of [".pad", ".key"]) {
      const key = document.querySelector(selector);
      const [dx, dy] = projection(selector);
      check(
        dx > 0 && dx < x && dy > 0 && dy < y,
        "Incorrect height on " + selector,
      );
      key.setAttribute("aria-pressed", "true");
      projection(selector, true);
      key.setAttribute("aria-pressed", "false");
    }
    setPanelLight(45, 40);
    for (const selector of [
      ".rotary",
      ".pad",
      ".key",
      ".display",
      ".hardware",
      "#keys",
    ]) {
      const [dx, dy] = projection(selector, selector === "#keys");
      check(dx < 0 && dy > 0, "Shadow did not mirror on " + selector);
    }
    check(
      style(".cap").backgroundImage !== original[2],
      "Stationary rim under moving light",
    );
    setPanelLight(315, 65);
    check(
      projection(".rotary")[0] < x,
      "Higher light should shorten the shadow",
    );
    setPanelLight(315, 40);
  });
}
(async () => {
  const browser = await chromium.launch({
    headless: true,
    executablePath:
      "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    args: ["--disable-background-networking", "--disable-gpu"],
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1120, height: 612 },
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.route("**/*", (route) => {
      const u = new URL(route.request().url());
      if (u.host !== "test.invalid") return route.abort();
      if (u.pathname === "/")
        return route.fulfill({ contentType: "text/html", body: mock });
      if (["/play.html", "/panel.css", "/panel.js"].includes(u.pathname))
        return route.fulfill({ path: "package/web" + u.pathname });
      return route.abort();
    });
    await page.goto("https://test.invalid/");
    const p = page.frames().find((f) => f.parentFrame());
    await p.waitForSelector("#light.ready", { timeout: 4000 });
    for (const [width, height] of [
      [1120, 612],
      [800, 460],
      [390, 740],
      [1360, 760],
    ]) {
      await page.setViewportSize({ width, height });
      await page.waitForTimeout(100);
      assert.deepEqual(
        await p.evaluate(() => [
          document.documentElement.scrollWidth,
          document.documentElement.scrollHeight,
          document.querySelector("#cover").hidden,
        ]),
        [width, height, true],
      );
      if (width === 1120) await checkLight(p);
      await page.screenshot({ path: "artifacts/ui-" + width + ".png" });
      await p.locator("#lcd").click();
      await page.waitForTimeout(80);
      assert.equal(
        await p.locator("#expand").getAttribute("aria-pressed"),
        "true",
      );
      if (width === 1120) await checkLight(p);
      await page.screenshot({ path: "artifacts/large-" + width + ".png" });
      await p.locator("#expand").click();
      if (width === 1360)
        await p.evaluate(
          () => (document.documentElement.dataset.lighting = "day"),
        );
    }
    await page.screenshot({ path: "artifacts/ui-day.png" });
    await p.locator("#expand").click();
    await page.screenshot({ path: "artifacts/large-day.png" });
    await p.locator("#expand").click();
    await p.locator('[data-key="21"]').click();
    await p.locator('[data-id="master"]').focus();
    await page.keyboard.press("ArrowDown");
    // The host listens to keyboard events inside the focused plugin frame.
    await p.evaluate(() => {
      window.hostKeys = [];
      window.addEventListener("keydown", (event) => {
        if (!event.defaultPrevented) window.hostKeys.push(event.code);
      });
    });
    for (const key of ["a", "z", "q", "2", "w", ",", ".", "Space"])
      await page.keyboard.press(key);
    assert.deepEqual(await p.evaluate(() => window.hostKeys), [
      "KeyA",
      "KeyZ",
      "KeyQ",
      "Digit2",
      "KeyW",
      "Comma",
      "Period",
      "Space",
    ]);
    await p.locator('[data-id="6"]').focus();
    await page.keyboard.press("ArrowUp");
    // A linked controller moves the same dial without echoing a UI write.
    for (const [value, position] of [
      [66, 3],
      [66, 3],
      [63, 0],
    ]) {
      await page.evaluate((value) => {
        document.querySelector("iframe").contentWindow.postMessage(
          {
            protocol: "rackforge.plugin.web@1",
            kind: "parameter_changed",
            parameter_index: 76,
            value,
          },
          location.origin,
        );
      }, value);
      await p.waitForFunction(
        (position) =>
          Number(
            document
              .querySelector('[data-id="6"]')
              .getAttribute("aria-valuenow"),
          ) === position,
        position,
        { timeout: 2000 },
      );
    }
    await p.locator("#settings").click();
    await page.screenshot({ path: "artifacts/engine.png" });
    await p.locator("#clock").selectOption("120");
    await p.locator("#cancel").click();
    assert.equal(await p.locator("#clock").inputValue(), "240");
    await p.locator("#clock").selectOption("120");
    await p.locator("#apply").click();
    await page.waitForTimeout(100);
    const events = await page.evaluate(() => events);
    console.log(events, errors);
    // Each control has its own serialized queue.
    for (const [index, expected] of [
      [35, [1, 0]],
      [12, [884]],
      [68, [1]],
      [10, [120]],
    ])
      assert.deepEqual(
        events.filter(([i]) => i === index).map(([, value]) => value),
        expected,
      );
    assert.equal(events.length, 5);
    await page.goto("https://test.invalid/?config");
    const config = page.frames().find((f) => f.parentFrame());
    await config.waitForSelector("#engine[open]", { timeout: 3000 });
    assert.equal(await config.locator("#deck").isVisible(), false);
    assert.equal(await config.locator("#lead").isEnabled(), true);
    await config.locator("#lead").focus();
    await page.keyboard.press("ArrowRight");
    await page.waitForFunction(() => events.length > 0);
    assert.deepEqual(await page.evaluate(() => events[0]), [0, 17]);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
