import { card, devicePath, empty, escape, grid, headerReading, join, muted, photo, photoImage, region, showSlot, statsGrid, table, title, updateStats } from "./hardware.mjs";

const kinds = { fan_controller: "Fan controller", aio_cooler: "AIO cooler", rgb_controller: "RGB controller", lcd_display: "LCD display" };
const count = (n, label) => `${n} ${label}${n === 1 ? "" : "s"}`;
const temp = value => value == null ? "" : `${Math.round(value)}°C`;

function stats({ cooling: c, telemetry: t }) {
  const probes = c.headers.filter(h => h.kind === "thermal_sensor").length;
  const g = t.gpu;
  const power = g?.powerWatts != null && `${Math.round(g.powerWatts)}${g.powerLimitWatts ? " / " + g.powerLimitWatts : ""} W`;
  return [
    ["Fan & pump headers", count(c.headers.length, "header"), join(`${c.headers.length - probes} fan/pump`, count(probes, "probe"))],
    ["GPU cooling", g ? join(temp(g.tempC), g.fanPct != null && `Fan ${g.fanPct}%`) || g.name : "No discrete GPU telemetry",
      join(power, g?.clockMhz != null && `${g.clockMhz} MHz`)],
    ["Cooling & RGB controllers", count(c.controllers.length, "controller"), c.activeSoftware.join(", ")],
    ["Sensor feeds", join(count(t.liveFanCount, "live fan"), t.hottestTempC != null && `${temp(t.hottestTempC)} peak`), t.sensorSources.join(", ")],
  ];
}

function controller(s, c) {
  const onboard = !Object.hasOwn(s.photos, c.photoKey) && ["motherboard-lcd-panel", "aura-led-controller"].includes(c.photoKey);
  const image = onboard ? muted(`Motherboard photo · ${s.board.product}`) + photoImage(s, s.board.photoKey, s.board.product) : photo(s, c.photoKey, c.name);
  return card(`${title(c.name)}
    <div class="sd-cluster"><span class="sd-badge">${escape(kinds[c.kind] || c.kind)}</span>
      ${c.software ? `<span class="sd-badge" data-tone="success">${escape(c.software)}</span>` : ""}</div>
    ${muted(join(c.vendor, c.bus))}
    ${image}
    ${c.location ? `<p class="sd-muted">${devicePath(c.location)}</p>` : ""}
    <div class="sd-cluster">${showSlot(s, c.headerSlotId, "Show on board")}</div>`);
}

export function cooling(s) {
  const c = s.cooling;
  const board = h => showSlot(s, h.slotId, "Show on board");
  return statsGrid(stats(s))
    + '<div class="sd-banner" data-tone="pending" id="sensor-note" hidden></div>'
    + region("Motherboard fan, pump & thermal headers", c.headers.length
      ? table("Cooling headers", ["Header", "Type", "Live reading", "Connected", "Board"],
        c.headers.map(h => [escape(h.designator), escape(h.categoryLabel), headerReading(h, "—"), escape(h.connectedSummary || "—"), board(h)]))
      : empty("No cooling headers reported"))
    + region("USB fan, cooling & RGB controllers", c.controllers.length ? grid(c.controllers.map(c => controller(s, c))) : empty("No controllers detected"))
    + region("Addressable RGB headers", c.rgbHeaders.length
      ? table("Addressable RGB headers", ["Header", "Type", "Board"], c.rgbHeaders.map(h => [escape(h.designator), escape(h.categoryLabel), board(h)]))
      : empty("No addressable RGB headers reported"))
    + region("Live telemetry sensors", `<div id="sensor-list"></div>`);
}

function reading(value, unit) {
  return value == null ? "—" : value.toLocaleString(undefined, { maximumFractionDigits: 3 }) + (/^[°%]/.test(unit) ? "" : " ") + unit;
}

export function updateHeaders(root, s) {
  const sensors = new Map();
  for (const r of s.telemetry.sensors) {
    if (r.headerId && !sensors.has(r.headerId)) sensors.set(r.headerId, r);
  }
  for (const node of root.querySelectorAll("[data-header]")) {
    const sensor = sensors.get(node.dataset.header);
    const text = sensor ? reading(sensor.value, sensor.unit) : node.dataset.fallback;
    if (text !== node.textContent) node.textContent = text;
  }
}

function sensorRows(t) {
  const rows = t.sensors.map(r => [r.group, r.label, reading(r.value, r.unit), r.source]);
  const g = t.gpu;
  if (g?.vramUsedBytes != null && g.vramTotalBytes) {
    const gib = value => (value / 2 ** 30).toFixed(1);
    rows.push([g.name, "VRAM", `${gib(g.vramUsedBytes)} / ${gib(g.vramTotalBytes)} GiB`, "NVIDIA NVML"]);
  }
  if (g?.memClockMhz != null) rows.push([g.name, "Memory clock", reading(g.memClockMhz, "MHz"), "NVIDIA NVML"]);
  return rows;
}

export function updateCooling(root, s) {
  updateStats(root, stats(s));
  const note = root.querySelector("#sensor-note");
  const hwinfo = s.telemetry.sensorSources.includes("HWiNFO64");
  const matched = s.telemetry.sensors.some(r => r.headerId);
  const text = hwinfo
    ? !matched && s.cooling.headers.length ? "HWiNFO64 is active, but no sensor labels match the motherboard headers." : ""
    : s.cooling.sensorSources.includes("HWiNFO64") ? "Enable HWiNFO64 Shared Memory for motherboard readings." : s.cooling.sensorNote;
  if (note.textContent !== (text ?? "")) note.textContent = text;
  note.hidden = !text;
  const list = root.querySelector("#sensor-list");
  const rows = sensorRows(s.telemetry);
  const body = list.querySelector("tbody");
  if (!body || body.rows.length !== rows.length) {
    list.innerHTML = rows.length ? table("Live sensors", ["Group", "Sensor", "Reading", "Source"],
      rows.map(row => row.map(escape))) : empty("No live sensor readings");
    return;
  }
  rows.forEach((row, i) => row.forEach((value, j) => {
    const cell = body.rows[i].cells[j];
    if (cell.textContent !== value) cell.textContent = value;
  }));
}
