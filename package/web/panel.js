"use strict";
// One distant source for the entire instrument, including both layouts.
// Bearing is clockwise from screen up. Elevation is above the panel plane.
function setPanelLight(bearing, elevation) {
  const radians = Math.PI / 180;
  const az = bearing * radians;
  const el = elevation * radians;
  const x = Math.sin(az),
    y = -Math.cos(az);
  const root = document.documentElement.style;
  root.setProperty("--light-x", x.toFixed(6));
  root.setProperty("--light-y", y.toFixed(6));
  root.setProperty("--light-angle", ((bearing + 180) % 360) + "deg");
  root.setProperty("--projection", (1 / Math.tan(el)).toFixed(6));

  // Sample the 45° machined edge in its local radial/tangent frame.
  // For a viewer straight ahead, the half vector bisects the light and +Z.
  // The Ward highlight is narrower along the grain than across it.
  const half = (el + Math.PI / 2) / 2;
  const stops = [];
  for (let angle = 0; angle <= 360; angle += 10) {
    const phi = angle * radians - az;
    const radial = Math.cos(phi);
    const diffuse = Math.max(
      0,
      (Math.sin(el) + Math.cos(el) * radial) * Math.SQRT1_2,
    );
    const normalH = (Math.sin(half) + Math.cos(half) * radial) * Math.SQRT1_2;
    let glint = 0;
    if (diffuse > 0 && normalH > 0) {
      const tangent = Math.cos(half) * Math.sin(phi);
      const slope = (Math.sin(half) - Math.cos(half) * radial) * Math.SQRT1_2;
      glint = Math.exp(
        -((tangent / (0.25 * normalH)) ** 2 + (slope / (0.6 * normalH)) ** 2),
      );
    }
    const level = Math.round(34 + 94 * diffuse + 95 * glint);
    stops.push(
      "rgb(" +
        level +
        " " +
        (level + 5) +
        " " +
        (level + 13) +
        ") " +
        angle +
        "deg",
    );
  }
  root.setProperty("--knob-chamfer", "conic-gradient(" + stops.join(",") + ")");
}
setPanelLight(315, 40);

const $ = (id) => document.getElementById(id);
const protocol = "rackforge.plugin.web@1";
const values = Array(79).fill(0).fill(64, 70, 77),
  base = values.slice(),
  requests = new Map(),
  writes = new Map();
const held = new Map(),
  contacts = [],
  dials = new Map();
let serial = 0,
  context = null,
  connected = false,
  hasFrame = false,
  bootTimer,
  confirmIndex,
  confirmValue;
const names = [
  "Oct-",
  "Oct+",
  "FX",
  "Sel",
  "Env",
  "LFO",
  "Edit",
  "Glo",
  "Home",
  "Save",
  "Arp",
  "Seq",
  "Play",
  "Rec",
];
const details = [
  "Octave down",
  "Octave up",
  "Effects",
  "Scale",
  "Envelope",
  "Low frequency oscillator",
  "Edit",
  "Global",
  "Home",
  "Save in emulated flash for this session",
  "Arpeggiator",
  "Sequencer",
  "Play",
  "Record",
];
const canPlay = () =>
  connected && !loading && values[7] === 1 && !context?.isolated;

function notice(message) {
  $("problem").textContent = message;
  $("notice").hidden = !message;
}
function request(method, params, done, timeout = 4500) {
  const request_id = "fm1-" + ++serial;
  const timer = setTimeout(() => {
    requests.delete(request_id);
    done(undefined, "RackForge did not respond.");
  }, timeout);
  requests.set(request_id, { timer, done });
  parent.postMessage(
    { protocol, kind: "request", request_id, method, params },
    location.origin,
  );
}
// RackForge delivers MIDI Learn changes through its parameter snapshots.
// Keep local endless turns independent of the controller's finite travel.
function receiveValue(index, value) {
  // The first frame can arrive before the final progress update.
  if (index === 77 && value < values[77]) hasFrame = false;
  if (index >= 70 && index < 77 && value !== values[index])
    dials.get(index - 70).turn(value - values[index]);
  values[index] = value;
}
function sync(after) {
  request("plugin.parameters", {}, (result, error) => {
    if (error || !Array.isArray(result?.values)) {
      connected = false;
      notice(error || "Unavailable parameter data.");
    } else {
      for (const item of result.values)
        if (!writes.has(item.index)) receiveValue(item.index, item.value);
      connected = result.values.some((p) => p.index === 78);
      notice(connected ? "" : "Update RF-FM1 to use this panel.");
      if (connected && result.panel_base64) receiveFrame(result.panel_base64);
    }
    if (typeof after === "function") after();
    else draw();
  });
}
// Serialize each control independently. Retain both edges of a key, but
// coalesce continuous adjustments while a previous value is in flight.
function send(index, value) {
  if (!connected) return;
  const queue = writes.get(index);
  if (queue) {
    if (index < 14) queue.splice(1);
    if (queue.length < 16) queue.push(value);
    else if (index < 55) queue.splice(1, queue.length - 1, value);
    return;
  }
  writes.set(index, [value]);
  pump(index);
}
function pump(index) {
  const queue = writes.get(index);
  request(
    "plugin.set_parameter",
    { parameter_index: index, value: queue[0] },
    (result, error) => {
      if (error) {
        notice(error);
        if (index < 14) queue.length = 1;
      } else if (index < 14)
        values[index] = Number.isFinite(result?.value)
          ? result.value
          : queue[0];
      queue.shift();
      if (queue.length) pump(index);
      else {
        writes.delete(index);
        if (index < 14) draw();
      }
    },
  );
}
function setKey(source, id) {
  const old = held.get(source);
  if (old === id) return;
  if (old !== undefined) {
    held.delete(source);
    if (![...held.values()].includes(old)) {
      contacts[old].setAttribute("aria-pressed", "false");
      send(14 + old, 0);
    }
  }
  if (id === undefined || !canPlay() || !contacts[id]) return;
  if (![...held.values()].includes(id)) {
    contacts[id].setAttribute("aria-pressed", "true");
    send(14 + id, 1);
  }
  held.set(source, id);
}
function release() {
  for (const source of [...held.keys()]) setKey(source);
}
function contact(id, label, description, style, container) {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = style;
  btn.dataset.key = id;
  btn.dataset.rackforgeParameterIndex = 14 + id;
  btn.title = description;
  btn.setAttribute("aria-label", description);
  btn.setAttribute("aria-pressed", "false");
  btn.disabled = true;
  if (id === 12) btn.innerHTML = "<b>PLAY</b>STOP";
  else btn.append(document.createTextNode(label));
  btn.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    btn.setPointerCapture(e.pointerId);
    setKey(e.pointerId, id);
  });
  if (id >= 14)
    btn.addEventListener("pointermove", (e) => {
      if (!btn.hasPointerCapture(e.pointerId)) return;
      const key = document
        .elementFromPoint(e.clientX, e.clientY)
        ?.closest(".key");
      setKey(e.pointerId, key ? Number(key.dataset.key) : undefined);
    });
  for (const event of ["lostpointercapture", "pointerup", "pointercancel"]) {
    btn.addEventListener(event, (e) => setKey(e.pointerId));
  }
  btn.addEventListener("click", (e) => {
    if (e.detail !== 0) return;
    const token = Symbol();
    setKey(token, id);
    setTimeout(() => setKey(token), 100);
  });
  container.append(btn);
  contacts.push(btn);
  return btn;
}
names.forEach((name, id) =>
  contact(
    id,
    name,
    details[id],
    "pad" + (id < 2 || [6, 7, 8, 9, 10, 11, 13].includes(id) ? " dark" : ""),
    id < 2 ? $("octaves") : $("switches"),
  ),
);
let white = 0,
  upper = 0;
const markings = [
  "OP1",
  "OP2",
  "OP3",
  "OP4",
  "OP5",
  "OP6",
  "PIT",
  "GLO",
  "MONO",
  "POLY",
  "",
];
for (let n = 53; n <= 79; n++) {
  const pitch = [
    "C",
    "C♯",
    "D",
    "D♯",
    "E",
    "F",
    "F♯",
    "G",
    "G♯",
    "A",
    "A♯",
    "B",
  ][n % 12];
  const note = pitch + (Math.floor(n / 12) - 1),
    black = pitch.length > 1;
  const mark = black ? markings[upper++] : "";
  const key = contact(
    n - 39,
    mark,
    note + (mark ? " · " + mark : ""),
    "key" + (black ? " upper" : "") + (mark ? " marked" : ""),
    $("keys"),
  );
  key.style.setProperty("--pos", black ? white - 0.5 : white++);
}
for (const place of [4, 7, 11, 14]) {
  const hole = document.createElement("i");
  hole.className = "hole";
  hole.style.left = 1.16 + place * 6.065 + "%";
  $("keys").append(hole);
}

function createDial(id, label, container) {
  const el = document.createElement("div");
  el.className = "dial";
  el.dataset.id = id;
  const master = id === "master";
  el.dataset.rackforgeParameterIndex = master ? 12 : 70 + id;
  const cap = document.createElement("span");
  cap.className = "cap";
  const rotary = document.createElement("span");
  rotary.className = "rotary";
  // The pointer moves independently of the lit metal and its cast shadow.
  const pointer = document.createElement("span");
  pointer.className = "pointer";
  cap.append(pointer);
  rotary.append(cap);
  el.append(
    rotary,
    Object.assign(document.createElement("span"), {
      className: "label",
      textContent: label,
    }),
  );
  const readout = document.createElement("output");
  el.append(readout);
  el.setAttribute("role", "slider");
  el.setAttribute("aria-label", label);
  el.setAttribute("aria-valuemin", master ? 0 : -9999);
  el.setAttribute("aria-valuemax", master ? 1023 : 9999);
  el.title = label + " · drag vertically, scroll or use arrows";
  el.tabIndex = 0;
  let position = 0,
    timer,
    drag = null,
    wheel = 0;
  function display(n) {
    position = n;
    el.setAttribute("aria-valuenow", n);
    el.setAttribute(
      "aria-valuetext",
      master ? Math.round(n / 10.23) + " percent" : n + " relative steps",
    );
    el.style.setProperty(
      "--angle",
      (master ? (270 * n) / 1023 - 135 : (n % 20) * 18) + "deg",
    );
    readout.textContent = master
      ? Math.round(n / 10.23) + "%"
      : (n > 0 ? "+" : "") + n;
  }
  function turn(steps) {
    display(Math.max(-9999, Math.min(9999, position + steps)));
  }
  function adjust(steps) {
    if (!canPlay() || !steps) return;
    el.classList.add("active");
    clearTimeout(timer);
    timer = setTimeout(() => el.classList.remove("active"), 225);
    if (master) {
      display(Math.min(1023, Math.max(0, position + steps)));
      send(12, position);
    } else {
      const count = Math.min(6, Math.abs(steps));
      for (let i = 0; i < count; i++)
        send(55 + 2 * id + (steps > 0 ? 1 : 0), 1);
      turn(Math.sign(steps) * count);
    }
  }
  el.onpointerdown = (e) => {
    if (e.button !== 0 || !canPlay()) return;
    el.focus({ preventScroll: true });
    el.setPointerCapture(e.pointerId);
    drag = { y: e.clientY, id: e.pointerId };
  };
  el.onpointermove = (e) => {
    if (drag?.id !== e.pointerId) return;
    const unit = master ? 1 : 12;
    const delta = Math.trunc((drag.y - e.clientY) / unit);
    if (delta) {
      drag.y -= delta * unit;
      adjust(delta * (master ? (e.shiftKey ? 1 : 4) : 1));
    }
  };
  el.onlostpointercapture = () => {
    drag = null;
  };
  el.addEventListener(
    "wheel",
    (e) => {
      if (!canPlay() || !e.deltaY) return;
      e.preventDefault();
      const delta = e.deltaMode ? e.deltaY * 32 : e.deltaY;
      if (Math.sign(delta) !== Math.sign(wheel)) wheel = 0;
      wheel += delta;
      if (Math.abs(wheel) >= 32) {
        adjust(-Math.sign(wheel) * (master ? 16 : 1));
        wheel = 0;
      }
    },
    { passive: false },
  );
  el.onkeydown = (e) => {
    const dir = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[
      e.key
    ];
    if (!dir) return;
    e.stopPropagation();
    e.preventDefault();
    adjust(dir * (master ? 16 : 1));
  };
  display(master ? 900 : 0);
  dials.set(id, { display, turn, el });
  $(container).append(el);
}
for (const [id, name] of [
  ["master", "Master"],
  [0, "Select"],
  [6, "Presets"],
  [1, "Algorithm"],
])
  createDial(id, name, "voice");
for (let i = 0; i < 4; i++) createDial(i + 2, "Knob" + (i + 1), "macros");

const ctx = $("lcd").getContext("2d", { alpha: false }),
  image = ctx.createImageData(240, 240);
const pixels = new Uint32Array(image.data.buffer);
function receiveFrame(text) {
  try {
    if (typeof text !== "string" || text.length > 175000) throw Error();
    const packet = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const data = new DataView(packet.buffer);
    if (packet[0] !== 1 || packet[1] > 1 || packet.length < 51) throw Error();
    let pos = 0;
    for (let i = 49; i < packet.length; ) {
      const count = packet[1] ? data.getUint16(i, true) : 1;
      if (packet[1]) i += 2;
      const rgb = data.getUint16(i, true);
      i += 2;
      if (!count || pos + count > pixels.length) throw Error();
      const r = rgb >> 11,
        g = (rgb >> 5) & 63,
        b = rgb & 31;
      const color =
        0xff000000 |
        (((b << 3) | (b >> 2)) << 16) |
        (((g << 2) | (g >> 4)) << 8) |
        ((r << 3) | (r >> 2));
      pixels.fill(color, pos, pos + count);
      pos += count;
    }
    if (pos !== pixels.length) throw Error();
    ctx.putImageData(image, 0, 0);
    const mask = data.getUint32(45, true);
    contacts.forEach((btn, id) => {
      const intensity = Math.sqrt(Math.min(1, packet[id + 2] / 20.4));
      btn.style.setProperty("--lit", Math.round(intensity * 100) + "%");
      btn.classList.toggle("lit", intensity > 0.5);
      btn.classList.toggle("midi", id >= 14 && !!(mask & (1 << (id - 14))));
    });
    hasFrame = true;
    if (canPlay() && values[77] === 100) $("cover").hidden = true;
  } catch {
    notice("The host sent an invalid display frame.");
  }
}

// File grants are managed by RackForge. Only the chosen firmware is installed.
const factoryFile = "felucca-1.8.5.fwsc";
const library = $("library");
let known = [],
  grants = [],
  chosen = null,
  loading = false,
  picking = false;
let pendingName = "";
const fingerprint = (item) =>
  parseInt(item.sha256.slice(0, 8).match(/../g).reverse().join(""), 16);
function activeName() {
  if (values[78] < 2) return "Felucca 1.8.5";
  const item = known.find((f) => fingerprint(f) === values[78]);
  if (item) return item.name + " " + item.version;
  try {
    return (
      localStorage.getItem("rf-fm1.file." + values[78]) || "Local firmware"
    );
  } catch {
    return "Local firmware";
  }
}
function displayFirmware() {
  const name = activeName();
  $("current").textContent = name;
  $("choose").title = "Firmware library · " + name;
  $("configName").textContent = name;
  $("choose").disabled = $("configFirmware").disabled =
    !connected || !!context?.isolated || loading;
  if (values[78] === 1) $("status").textContent = "Using fallback";
}
// RackForge allows activation of existing grants in PLAY. Picking a file
// or clearing the override requires CONFIG or Desktop's native picker.
function canManageFiles() {
  return (
    context?.surface === "config" ||
    (context?.surface === "play" &&
      !context.isolated &&
      !!context.host?.desktop_resource_picker)
  );
}
function updatePicker() {
  $("addFiles").disabled = loading || picking || !canManageFiles();
  $("addFiles").textContent = picking
    ? "Choosing…"
    : context?.host?.desktop_resource_picker
      ? "+ Add files"
      : "+ Add file";
}
function renderLibrary() {
  const query = $("filter").value.trim().toLowerCase();
  const list = $("choices");
  list.replaceChildren();
  const byName = new Map(
    known.map((item, i) => [item.file, { ...item, rank: i }]),
  );
  const files = [{ display_name: factoryFile, grant_id: "" }, ...grants];
  const rows = files
    .map((grant) => ({ grant, meta: byName.get(grant.display_name) }))
    .sort((a, b) => (a.meta?.rank ?? -1) - (b.meta?.rank ?? -1));
  $("total").textContent = files.length;
  const active = activeName();
  for (const { grant, meta } of rows) {
    const factory = !grant.grant_id;
    const name = meta?.name || grant.display_name.replace(/\.fwsc$/i, "");
    const label = meta ? name + " " + meta.version : name;
    const on = factory
      ? values[78] === 0
      : meta
        ? values[78] === fingerprint(meta)
        : active === label;
    if (
      ![name, grant.display_name, meta?.author, meta?.version]
        .join(" ")
        .toLowerCase()
        .includes(query)
    )
      continue;
    const row = document.createElement("button");
    row.type = "button";
    row.className = "fwRow";
    row.disabled = factory && !canManageFiles();
    row.dataset.grantId = grant.grant_id;
    row.setAttribute(
      "aria-pressed",
      String(grant.grant_id === chosen?.grant_id),
    );
    row.title = grant.display_name;
    const title = document.createElement("strong"),
      details = document.createElement("small"),
      badge = document.createElement("span");
    title.textContent = name;
    details.textContent = meta
      ? meta.version + " · " + Math.round(meta.size / 1000) + " KB"
      : "Local file";
    badge.textContent = on
      ? "Active"
      : factory
        ? "Built in"
        : meta
          ? "↓ " + meta.installs.toLocaleString("en")
          : "Local";
    row.classList.toggle("current", on);
    row.append(title, details, badge);
    row.onclick = () => {
      if (loading || picking) return;
      chosen = grant;
      for (const el of list.children)
        el.setAttribute("aria-pressed", String(el === row));
      $("loadFirmware").disabled = false;
      $("loadFirmware").textContent = on
        ? "Reload"
        : factory
          ? "Restore"
          : "Load";
      $("fwError").hidden = true;
      $("fwDetail").textContent = meta
        ? meta.author + " · " + meta.repo
        : grant.display_name;
    };
    list.append(row);
  }
  $("empty").hidden = !!list.children.length;
}
function libraryError(message) {
  $("fwError").textContent = message;
  $("fwError").hidden = !message;
}
function resetChoice() {
  chosen = null;
  $("loadFirmware").disabled = true;
  $("loadFirmware").textContent = "Load";
  $("fwDetail").textContent = canManageFiles()
    ? "Choose a firmware to load"
    : "Use CONFIG to add files or restore Felucca.";
}
function receiveGrants(items) {
  grants = items.filter(
    (g) =>
      g?.resource_id === "firmware" &&
      g.kind === "file" &&
      /\.fwsc$/i.test(g.display_name),
  );
  renderLibrary();
}
let libraryRequest = 0;
function openLibrary() {
  if (loading || library.open) return;
  release();
  resetChoice();
  $("filter").value = "";
  libraryError("");
  receiveGrants([]);
  library.showModal();
  updatePicker();
  $("addFiles").disabled = true;
  const id = ++libraryRequest;
  request("plugin.resource_bindings", {}, (items, error) => {
    if (!library.open || id !== libraryRequest) return;
    updatePicker();
    if (error || !Array.isArray(items))
      return libraryError(error || "Library unavailable.");
    receiveGrants(items);
  });
}
$("filter").oninput = () => {
  resetChoice();
  renderLibrary();
};
$("choose").onclick = $("configFirmware").onclick = openLibrary;
$("closeLibrary").onclick = () => library.close();
library.oncancel = (e) => {
  if (loading || picking) e.preventDefault();
};
$("addFiles").onclick = () => {
  if (loading || picking || !canManageFiles()) return;
  picking = true;
  resetChoice();
  libraryError("");
  $("closeLibrary").disabled = true;
  updatePicker();
  request(
    "plugin.select_resource",
    {
      resource_id: "firmware",
      extensions: ["fwsc"],
      multiple: !!context.host?.desktop_resource_picker,
    },
    (result, error) => {
      picking = false;
      $("closeLibrary").disabled = false;
      updatePicker();
      if (error) {
        if (!/cancel/i.test(error)) libraryError(error);
        return;
      }
      if (!result || (Array.isArray(result) && !result.length)) return;
      const entries = (Array.isArray(result) ? result : [result]).filter(
        (f) => f?.grant_id && /\.fwsc$/i.test(f.display_name),
      );
      if (!entries.length) return libraryError("Select an FM-1 .fwsc file.");
      $("filter").value = "";
      receiveGrants([
        ...new Map(
          [...entries, ...grants].map((g) => [g.grant_id, g]),
        ).values(),
      ]);
      const match = [...$("choices").children].find(
        (el) => el.dataset.grantId === entries[0].grant_id,
      );
      match?.click();
      match?.scrollIntoView({ block: "nearest" });
    },
    610000,
  );
};
$("loadFirmware").onclick = () => {
  if (
    !chosen ||
    loading ||
    picking ||
    context?.isolated ||
    (!chosen.grant_id && !canManageFiles())
  )
    return;
  const grant = chosen;
  const local = !!grant.grant_id;
  loading = true;
  release();
  libraryError("");
  $("loadFirmware").disabled =
    $("addFiles").disabled =
    $("closeLibrary").disabled =
    $("filter").disabled =
      true;
  $("loadFirmware").textContent = "Loading…";
  $("fwDetail").textContent = "Checking firmware…";
  pendingName = grant.display_name.replace(/\.fwsc$/i, "");
  library.classList.add("working");
  const method = !local
    ? "plugin.clear_resource"
    : context.surface === "config"
      ? "plugin.install_resource"
      : "plugin.activate_resource";
  request(
    method,
    {
      target_resource_id: "firmware",
      grant_id: grant.grant_id,
      entry_id: null,
    },
    (_, error) => {
      library.classList.remove("working");
      $("closeLibrary").disabled = $("filter").disabled = false;
      if (error) {
        loading = false;
        updatePicker();
        pendingName = "";
        resetChoice();
        libraryError(
          /reject|invalid|validat/i.test(error)
            ? "This file is not a valid FM-1 firmware (4 MiB maximum)."
            : error,
        );
        draw();
        return;
      }
      library.close();
      hasFrame = false;
      previousStatus = -1;
      values[7] = values[77] = 0;
      draw();
      sync(() => {
        loading = false;
        if (connected && local && values[78] > 1) {
          try {
            localStorage.setItem("rf-fm1.file." + values[78], pendingName);
          } catch {}
        }
        pendingName = "";
        draw();
      });
    },
    35000,
  );
};
fetch("community.json")
  .then((r) => r.json())
  .then((catalog) => {
    known = catalog.firmwares;
    displayFirmware();
    if (library.open) renderLibrary();
  })
  .catch(() => {
    /* File names still work offline on hosts without metadata. */
  });

let previousStatus = -1;
function draw() {
  const [
    lead,
    latency,
    count,
    gaps,
    notes,
    rate,
    block,
    status,
    drops,
    target,
    clock,
    misses,
    master,
  ] = values;
  const ready = canPlay(),
    failed = status === 2;
  const direct = ready && target === 0;
  if (previousStatus !== status) {
    if (status !== 1) {
      release();
      for (const [id, dial] of dials) if (id !== "master") dial.display(0);
      for (const key of contacts) key.classList.remove("midi", "lit");
    }
    previousStatus = status;
    clearTimeout(bootTimer);
    if (ready && !hasFrame)
      bootTimer = setTimeout(() => {
        if (!hasFrame) {
          $("bootLabel").textContent = direct ? "WebAssembly ready" : "Waiting for LCD";
          sync();
        }
      }, 2500);
  }
  $("status").textContent = !connected
    ? "Connecting"
    : context?.isolated
      ? "Slot settings"
      : failed
        ? "Stopped"
        : ready
          ? "Ready"
          : "Starting";
  $("light").className = ready ? "ready" : failed ? "error" : "";
  displayFirmware();
  const booting = loading || values[77] < 100;
  $("cover").hidden = !failed && connected && !booting && hasFrame;
  $("cover").classList.toggle("stopped", failed || !!context?.isolated);
  $("bootLabel").textContent = context?.isolated
    ? "Open in Play"
    : failed
      ? "Boot failed"
      : !connected
        ? "Connecting"
        : loading
          ? "Loading"
          : values[77] < 100
            ? "Starting"
            : direct ? "WebAssembly ready" : "Preparing LCD";
  $("bootName").textContent = failed
    ? "Choose another firmware"
    : pendingName || activeName();
  $("bootProgress").value = values[77];
  $("bootProgress").hidden = failed || !connected || !!context?.isolated;
  for (const key of contacts) key.disabled = !ready;
  for (const { el } of dials.values()) {
    el.setAttribute("aria-disabled", String(!ready));
    el.tabIndex = ready ? 0 : -1;
  }
  $("lead").disabled = !connected || direct;
  $("clock").disabled = !connected;
  $("restart").disabled = !ready;
  if (!connected) return;
  if (!writes.has(12)) dials.get("master").display(master);
  if (!writes.has(0) && !$("lead").matches(":active")) {
    $("lead").value = lead;
    $("buffer").textContent = direct ? "Direct" : lead + " ms";
  }
  if ($("confirm").hidden && !writes.has(10)) $("clock").value = clock;
  $("target").textContent =
    direct ? "WebAssembly processes audio directly in host blocks." : target > lead + 0.05
      ? "Effective buffer for this block size: " + target.toFixed(1) + " ms."
      : "Raise the buffer if starved blocks increase.";
  if (rate)
    $("device").textContent = rate / 1000 + " kHz · " + block + " frames";
  let warning = false;
  for (const [i, id] of [
    [2, "count"],
    [3, "gaps"],
    [4, "notes"],
    [8, "drops"],
    [11, "misses"],
  ]) {
    if (values[i] < base[i]) base[i] = 0;
    const issue = [3, 8, 11].includes(i) && values[i] > base[i];
    warning ||= issue;
    $(id).textContent = values[i] - base[i];
    $(id).classList.toggle("warn", issue);
  }
  $("settings").classList.toggle("warn", warning);
  $("last").textContent = count > base[2] ? latency.toFixed(1) + " ms" : "—";
}

window.addEventListener("message", (e) => {
  const m = e.data;
  if (
    e.source !== parent ||
    e.origin !== location.origin ||
    m?.protocol !== protocol
  )
    return;
  if (m.kind === "context") {
    const first = !context;
    context = m;
    document.documentElement.dataset.lighting = m.host?.lighting;
    if (first) {
      sync();
      if (context.surface === "config") {
        document.body.classList.add("config");
        $("engine").setAttribute("open", "");
        $("engine").querySelector(".title button").hidden = true;
      }
    }
  } else if (m.kind === "parameter_changed") {
    if (
      !Number.isInteger(m.parameter_index) ||
      !Number.isFinite(m.value) ||
      m.parameter_index < 0 ||
      (m.parameter_index > 13 && m.parameter_index < 70) ||
      m.parameter_index >= values.length ||
      writes.has(m.parameter_index)
    )
      return;
    receiveValue(m.parameter_index, m.value);
    if (connected && (m.parameter_index < 14 || m.parameter_index >= 77))
      draw();
  } else if (m.kind === "panel_frame") {
    receiveFrame(m.data);
  } else if (m.kind === "response") {
    const req = requests.get(m.request_id);
    if (!req) return;
    clearTimeout(req.timer);
    requests.delete(m.request_id);
    req.done(
      m.result,
      m.ok ? null : m.error || "RackForge rejected this control.",
    );
  }
});
const display = document.querySelector(".display");
function setLayout(expanded) {
  $("instrument").classList.toggle("expanded", expanded);
  $("expand").setAttribute("aria-pressed", String(expanded));
  display.setAttribute("aria-pressed", String(expanded));
  $("expand").querySelector("span").textContent = expanded
    ? "Hardware"
    : "Large LCD";
  contacts[3].textContent = expanded ? "SCL" : "SEL";
  try {
    sessionStorage.setItem("org.rackforge.rffm1.large", expanded ? "1" : "0");
  } catch {}
}
$("expand").onclick = display.onclick = () =>
  setLayout(!$("instrument").classList.contains("expanded"));
display.onkeydown = (e) => {
  if (e.key === "Enter" || e.key === " ") {
    e.stopPropagation();
    e.preventDefault();
    if (!e.repeat) display.click();
  }
};
try {
  setLayout(sessionStorage.getItem("org.rackforge.rffm1.large") === "1");
} catch {}
for (const name of ["blur", "pagehide"]) window.addEventListener(name, release);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) release();
  else if (context) sync();
});
$("lead").oninput = (e) => {
  $("buffer").textContent = e.target.value + " ms";
};
$("lead").onchange = (e) => send(0, +e.target.value);
$("retry").onclick = sync;
$("settings").onclick = () => {
  release();
  $("engine").showModal();
  draw();
};
$("clear").onclick = () => {
  for (const i of [2, 3, 4, 8, 11]) base[i] = values[i];
  draw();
};
for (let mhz = 40; mhz <= 240; mhz++)
  if (mhz % 5 === 0 || mhz === 42) $("clock").add(new Option(mhz + " MHz", mhz));
function confirmRestart(index, value) {
  confirmIndex = index;
  confirmValue = value;
  $("confirm").hidden = false;
  $("cancel").focus();
}
function cancel() {
  $("confirm").hidden = true;
  $("clock").value = values[10];
}
$("clock").onchange = (e) => confirmRestart(10, +e.target.value);
$("restart").onclick = () => confirmRestart(69, 1);
$("cancel").onclick = cancel;
$("engine").onclose = cancel;
$("apply").onclick = () => {
  release();
  send(confirmIndex, confirmValue);
  if (context?.surface === "config") cancel();
  else $("engine").close();
};
draw();
if (parent !== window)
  parent.postMessage({ protocol, kind: "ready" }, location.origin);
else notice("Open RF-FM1 inside RackForge to connect to the audio engine.");
