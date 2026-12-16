// Render the actual panel in an offline browser. Only the three PNGs ship.
const { chromium } = require("../target/ui-test/node_modules/playwright-core");
const fs = require("node:fs");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const root = path.resolve(__dirname, "..");
const out = path.join(root, "package/branding");
const sizes = {
  icon: [512, 512, 2],
  banner: [1600, 400, 4],
  splash: [1920, 1080, 8],
};

function stage(kind) {
  const find = (selector) => document.querySelector(selector);
  document.body.className = kind;
  const brand = find(".brand");
  const mark = brand.querySelector("svg");

  const glass = find(".glass");
  // No host chrome or firmware-dependent information on a package cover.
  for (const el of document.querySelectorAll(
    "#notice, #cover, #choose, .headtools, dialog",
  ))
    el.remove();
  document.querySelectorAll(".dial").forEach((el, i) => {
    el.style.setProperty(
      "--angle",
      [48, -54, -110, 16, -52, 104, -12, 32][i] + "deg",
    );
  });
  if (kind === "icon") {
    glass.replaceChildren(mark);
    const keys = [...document.querySelectorAll(".key:not(.upper)")].slice(0, 5);
    find("#keys").replaceChildren(...keys);
    keys[2].classList.add("lit");
    return;
  }
  if (kind === "banner") {
    document.body.append(brand);
  }
  // Printed vents occupy the strip normally used by the host controls.
  const vents = document.createElement("div");
  vents.className = "vents";
  find("header").append(vents);
  for (const id of [15, 19, 21, 25, 28, 33, 37, 40])
    find('[data-key="' + id + '"]').classList.add("lit");
  for (const id of [2, 8, 12])
    find('[data-key="' + id + '"]').classList.add("lit");

  // Plot a family of phase-modulated waves on the panel's LCD. No captured
  // firmware pixels, patch labels or UI state enter the artwork.
  const lcd = find("#lcd");
  const n = (lcd.width = lcd.height = 900);
  const ctx = lcd.getContext("2d");
  const background = ctx.createRadialGradient(360, 390, 10, 420, 460, 640);
  background.addColorStop(0, "#103343");
  background.addColorStop(1, "#030911");
  ctx.fillStyle = background;
  ctx.fillRect(0, 0, n, n);
  for (let x = 20; x < n; x += 20)
    for (let y = 20; y < n; y += 20) {
      ctx.fillStyle =
        x % 100 === 0 || y % 100 === 0 ? "#96fdeb64" : "#89b7d82b";
      ctx.fillRect(x, y, 3, 3);
    }
  for (let i = 0; i < 30; i++) {
    const t = i / 29;
    ctx.beginPath();
    for (let x = 0; x <= n; x++) {
      const u = x / n;
      const phase = 2 * Math.PI * (1.6 * u - 0.47 * t);
      const amp = Math.sin(Math.PI * u) ** 0.78;
      const y =
        450 +
        amp *
          (233 * Math.sin(phase + 0.81 * Math.sin(phase * 2 + t * 1.8)) +
            (t - 0.5) * 302);
      ctx.lineTo(x, y);
    }
    ctx.strokeStyle = "hsl(" + (257 - t * 90) + " 95% " + (68 + t * 7) + "%)";
    ctx.lineWidth = i === 29 ? 9 : 4;
    ctx.shadowBlur = i === 29 ? 22 : 8;
    ctx.shadowColor = ctx.strokeStyle;
    ctx.stroke();
  }
}

async function render() {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({
    headless: true,
    executablePath:
      process.env.EDGE_PATH ||
      "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
    args: ["--disable-gpu", "--disable-background-networking"],
  });
  try {
    for (const [kind, [width, height, limit]] of Object.entries(sizes)) {
      const page = await browser.newPage({
        viewport: { width, height },
        deviceScaleFactor: 1,
      });
      await page.route(/^https?:/, (route) => route.abort());
      await page.goto(
        pathToFileURL(path.join(root, "package/web/play.html")).href,
      );
      await page.addStyleTag({ path: path.join(__dirname, "branding.css") });
      await page.evaluate(stage, kind);
      await page.evaluate(() => document.fonts.ready);
      const png = await page.screenshot({
        omitBackground: kind === "icon",
        animations: "disabled",
      });
      if (
        png.readUInt32BE(16) !== width ||
        png.readUInt32BE(20) !== height ||
        png.length > limit * 1024 ** 2
      )
        throw Error("Invalid " + kind);
      fs.writeFileSync(path.join(out, kind + ".png"), png);
      console.log(kind, width, height, png.length);
      await page.close();
    }
  } finally {
    await browser.close();
  }
}
render().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
