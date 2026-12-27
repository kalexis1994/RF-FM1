const { chromium } = require("../target/ui-test/node_modules/playwright-core"),
  fs = require("fs"),
  assert = require("node:assert/strict");
const frame = fs.readFileSync("artifacts/panel.playing.bin").toString("base64");
// Mock only RackForge messaging. The LCD data comes from check-panel.py.
const grants = JSON.parse(fs.readFileSync("package/web/community.json", "utf8"))
  .firmwares.filter((f) => f.name !== "Felucca")
  .map((f) => ({
    display_name: f.file,
    grant_id: f.file,
    resource_id: "firmware",
    kind: "file",
  }));
const mock =
  '<!doctype html><style>*{margin:0;border:0}iframe{width:100vw;height:100vh;display:block}</style><script>const values=[16,0,0,0,0,48000,480,1,0,16,240,0,900,100,...Array(56).fill(0),...Array(7).fill(64),100,0]; const events=[],resources=[];const remote=location.search.includes("remote");addEventListener("message",e=>{const m=e.data,reply=msg=>e.source.postMessage({protocol:m.protocol,...msg},e.origin);if(m.kind==="ready")reply({kind:"context",surface:location.search.includes("config")?"config":"play",host:{lighting:"night",desktop_resource_picker:!remote}});if(m.kind!=="request")return;if(m.method==="plugin.parameters")return reply({kind:"response",ok:true,request_id:m.request_id,result:{values:values.map((value,index)=>({value,index})),panel_base64:"' +
  frame +
  '"}});' +
  'const answer=(result,error)=>reply({kind:"response",ok:!error,request_id:m.request_id,result,error});' +
  'if(m.method==="plugin.resource_bindings")return answer(' +
  JSON.stringify(grants) +
  ");" +
  'resources.push([m.method,m.params]);' +
  'if(m.method==="plugin.select_resource")return remote?answer({grant_id:"new",display_name:"sloop-2.8.5.fwsc",resource_id:"firmware",kind:"file"}):answer(null,"Selection cancelled");' +
  'if(m.method==="plugin.install_resource")return answer({});' +
  'if(m.method==="plugin.clear_resource"){values[78]=0;values[77]=100;values[7]=1;return answer({})}' +
  'if(m.method==="plugin.activate_resource"){if(m.params.grant_id!=="sloop-2.8.5.fwsc")return answer(null,"Rejected");values[7]=0;values[77]=46;values[78]=4285416624;return answer({})}' +
  'events.push([m.params.parameter_index,m.params.value]);reply({kind:"response",ok:true,request_id:m.request_id,result:{value:m.params.value}})})</script><iframe src="/play.html"></iframe>';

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
      !document.querySelector(
        "#velocity,#vel,#shortcuts,#help,.meter,#left,#right,footer,#onset,#latency",
      ),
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
    const h1 = document.querySelector(".brand h1");
    const signature = document.querySelector(".brand .caption");
    check(
      signature.textContent === "Rackforge Instruments" &&
        signature.getBoundingClientRect().top >=
          h1.getBoundingClientRect().bottom,
      "Missing signature under RF-FM1",
    );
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
    // The two crisp, outward layers are the case wall, independent of light.
    const side = () =>
      style(".hardware")
        .boxShadow.split(/, (?![^()]*\))/)
        .filter((layer) => !layer.includes("inset"))
        .slice(0, 2)
        .join(", ");
    const nearSide = side();
    setPanelLight(45, 40);
    check(nearSide && side() === nearSide, "Light moved the chassis wall");
    for (const selector of [
      ".rotary",
      ".pad",
      ".key",
      ".display",
      ".hardware",
      "#settings",
      "#choose",
      "#keys",
    ]) {
      const [dx, dy] = projection(
        selector,
        selector === "#keys" || selector === "#choose",
      );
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
      hasTouch: true,
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.route("**/*", (route) => {
      const u = new URL(route.request().url());
      if (u.host !== "test.invalid") return route.abort();
      if (u.pathname === "/")
        return route.fulfill({ contentType: "text/html", body: mock });
      if (
        ["/play.html", "/panel.css", "/panel.js", "/community.json"].includes(
          u.pathname,
        )
      )
        return route.fulfill({ path: "package/web" + u.pathname });
      return route.abort();
    });
    await page.goto("https://test.invalid/");
    const p = page.frames().find((f) => f.parentFrame());
    await p.waitForSelector("#light.ready", { timeout: 4000 });
    for (const [width, height] of [
      [320, 640],
      [360, 640],
      [390, 740],
      [568, 320],
      [844, 390],
      [768, 1024],
      [1024, 768],
      [1360, 760],
    ]) {
      await page.setViewportSize({ width, height });
      await page.evaluate(() => window.scrollTo(0, 0));
      let smallLCD;
      for (const expanded of [false, true]) {
        const dimensions = await p.evaluate(() => {
          const box = (selector) =>
            document.querySelector(selector).getBoundingClientRect();
          const body = box(".hardware");
          const shell = document.querySelector(".hardware");
          const outer = getComputedStyle(shell);
          const corners = ["TopLeft", "TopRight", "BottomLeft", "BottomRight"];
          for (const layer of ["::before", "::after"]) {
            const inner = getComputedStyle(shell, layer);
            const inset = parseFloat(inner.left);
            if (
              ![inner.top, inner.bottom, inner.right].every(
                (edge) => Math.abs(parseFloat(edge) - inset) < 0.05,
              )
            )
              throw Error("Uneven bevel on " + layer);
            for (const corner of corners) {
              const radius = "border" + corner + "Radius";
              if (
                Math.abs(
                  parseFloat(outer[radius]) - inset - parseFloat(inner[radius]),
                ) > 0.05
              )
                throw Error("Non-concentric " + corner + " corner on " + layer);
            }
          }
          const buttons = [
            ...document.querySelectorAll(".hardware header button"),
          ];
          return {
            count: buttons.length,
            lcd: box(".display").width,
            fits:
              document.documentElement.scrollWidth === innerWidth &&
              body.top >= 11.9,
            usable: buttons.every((button, i) => {
              const b = button.getBoundingClientRect();
              return (
                b.width >= 48 &&
                b.height >= 48 &&
                b.left >= body.left &&
                b.right <= body.right &&
                b.top >= body.top &&
                b.bottom < box("#voice").top &&
                (!i ||
                  b.left - buttons[i - 1].getBoundingClientRect().right >= 8) &&
                button.contains(
                  document.elementFromPoint(b.left + 8, b.top + 10),
                )
              );
            }),
          };
        });
        assert.ok(
          dimensions.count === 3 && dimensions.fits && dimensions.usable,
          JSON.stringify({ width, height, expanded, dimensions }),
        );
        if (expanded)
          assert.ok(
            dimensions.lcd > smallLCD,
            "LCD should enlarge at " + width,
          );
        else smallLCD = dimensions.lcd;
        await p.locator("#expand").tap();
      }
      await p.locator("#settings").tap();
      await p.locator("#engine .title button").tap();
      await p.locator("#choose").tap();
      await p.waitForSelector(".fwRow");
      await p.locator(".fwRow").first().tap();
      if (width === 390 || width === 844)
        await page.screenshot({ path: "artifacts/picker-" + width + ".png" });
      assert.ok(
        await p.evaluate(() => {
          const dialog = document.querySelector("#library");
          return (
            dialog.scrollWidth <= dialog.clientWidth + 1 &&
            [...dialog.querySelectorAll("button, input")].every((b) => {
              const box = b.getBoundingClientRect();
              return box.height >= 48 && box.width >= 48;
            })
          );
        }),
        "Touch library at " + width,
      );
      await p.locator("#closeLibrary").tap();
    }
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
    await p.locator("#choose").click();
    await p.waitForFunction(
      () => document.querySelectorAll(".fwRow").length === 12,
      undefined,
      { timeout: 3000 },
    );
    await page.screenshot({ path: "artifacts/firmwares.png" });
    await p.locator("#addFiles").click();
    await p.waitForFunction(
      () => !document.querySelector("#addFiles").disabled,
    );
    assert.equal(await p.locator("#fwError").isVisible(), false);
    await p.locator("#filter").fill("skiff");
    await p.locator(".fwRow").click();
    await p.locator("#loadFirmware").click();
    await p.waitForSelector("#fwError", { timeout: 2000 });
    assert.equal(await p.locator("#current").textContent(), "Felucca 1.8.5");
    await p.locator("#filter").fill("sloop");
    await p.locator(".fwRow").click();
    await p.locator("#loadFirmware").click();
    await p.waitForSelector("#cover:not([hidden]) .spinner", { timeout: 2000 });
    await page.waitForTimeout(180);
    await page.screenshot({ path: "artifacts/starting.png" });
    assert.equal(await p.locator("#bootProgress").getAttribute("value"), "46");
    await page.evaluate((frameForTest) => {
      const notify = (msg) =>
        document
          .querySelector("iframe")
          .contentWindow.postMessage(
            { protocol: "rackforge.plugin.web@1", ...msg },
            location.origin,
          );
      notify({ kind: "panel_frame", data: frameForTest });
      for (const [parameter_index, value] of [
        [77, 80],
        [77, 100],
        [7, 1],
      ])
        notify({ kind: "parameter_changed", parameter_index, value });
    }, frame);
    await p.waitForSelector("#cover[hidden]", {
      state: "attached",
      timeout: 2000,
    });
    assert.equal(await p.locator("#current").textContent(), "SLOOP 2.8.5");
    await p.locator("#choose").click();
    await p.locator(".fwRow").filter({ hasText: "Felucca" }).click();
    await p.locator("#loadFirmware").click();
    await p.waitForFunction(
      () => document.querySelector("#current").textContent === "Felucca 1.8.5",
    );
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
    assert.equal(
      await p.locator("#engine #device").textContent(),
      "48 kHz · 480 frames",
    );
    assert.ok(await p.locator("#engine #last").isVisible());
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
    // Browser PLAY can activate existing grants. New files and factory
    // restore are only available from CONFIG on this host.
    await page.goto("https://test.invalid/?remote");
    const remote = page.frames().find((f) => f.parentFrame());
    await remote.locator("#choose").click();
    await remote.waitForSelector('.fwRow[data-grant-id="sloop-2.8.5.fwsc"]');
    assert.equal(await remote.locator("#addFiles").isEnabled(), false);
    assert.equal(await remote.locator('.fwRow[data-grant-id=""]').isEnabled(), false);
    await remote.locator('.fwRow[data-grant-id="sloop-2.8.5.fwsc"]').click();
    await remote.locator("#loadFirmware").click();
    await remote.waitForSelector("#library", { state: "hidden", timeout: 3000 });
    assert.equal(await page.evaluate(() => resources.at(-1)[0]), "plugin.activate_resource");
    await page.goto("https://test.invalid/?config&remote");
    const config = page.frames().find((f) => f.parentFrame());
    await config.waitForSelector("#engine[open]", { timeout: 3000 });
    assert.equal(await config.locator("#deck").isVisible(), false);
    assert.equal(await config.locator("#lead").isEnabled(), true);
    await config.locator("#lead").focus();
    await page.keyboard.press("ArrowRight");
    await page.waitForFunction(() => events.length > 0);
    assert.deepEqual(await page.evaluate(() => events[0]), [0, 17]);
    await config.locator("#configFirmware").click();
    await config.locator("#addFiles").click();
    await config.waitForSelector('.fwRow[data-grant-id="new"][aria-pressed="true"]');
    assert.equal(await page.evaluate(() => resources.at(-1)[1].multiple), false);
    await config.locator("#loadFirmware").click();
    await config.waitForSelector("#library", { state: "hidden", timeout: 3000 });
    assert.deepEqual(
      await page.evaluate(() => resources.at(-1)),
      ["plugin.install_resource", { target_resource_id: "firmware", grant_id: "new", entry_id: null }],
    );
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
