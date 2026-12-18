import { join } from "./hardware.mjs";

const links = document.querySelectorAll(".sd-rail-item");
const content = document.querySelector(".sd-shell-content");

export function navigate(show) {
  function visit() {
    const active = Array.from(links).find(link => link.hash === location.hash) ?? links[0];
    const page = active.hash.slice(1);
    const label = active.querySelector("span").textContent;
    document.getElementById("section-label").textContent = label;
    for (const link of links) {
      if (link === active) link.setAttribute("aria-current", "page");
      else link.removeAttribute("aria-current");
    }
    for (const section of content.querySelectorAll("[data-page]")) section.hidden = section.dataset.page !== page;
    document.getElementById("hardware").hidden = page === "settings" || page === "releases";
    content.scrollTop = 0;
    show(page);
  }
  window.addEventListener("hashchange", () => {
    document.getElementById("main").focus();
    if (location.hash !== "#main") visit();
  });
  visit();
}

const samples = [];
let lastSample;
const cell = id => document.getElementById("bar-" + id);
const compact = name => name.length > 14 ? name.slice(0, 13) + "…" : name;
export const clock = t => t.cpuFreqMhz ? `${(t.cpuFreqMhz / 1000).toFixed(2)} GHz` : "— GHz";
export const memory = t => t.memoryTotalBytes
  ? `${(t.memoryUsedBytes / 2 ** 30).toFixed(1)}/${(t.memoryTotalBytes / 2 ** 30).toFixed(1)} GiB` : "—";

function thermal(t, headers) {
  const g = t.gpu;
  const temp = g ? g.tempC : t.hottestTempC;
  const name = g?.name.replace(/^(NVIDIA (GeForce )?|AMD (Radeon )?)/i, "");
  const fans = headers.filter(h => h.kind !== "thermal_sensor").length;
  cell("gpu").textContent = join(name ? compact(name) : temp != null ? "Hottest" : `${fans} fan headers`,
    temp != null && `${Math.round(temp)}°C`);
  cell("gpu-extra").textContent = g ? join(g.powerWatts != null && `${Math.round(g.powerWatts)} W`,
    g.fanPct != null && `Fan ${g.fanPct}%`) : temp != null ? compact(t.hottestLabel || "") : "";
  cell("gpu").parentElement.dataset.sdTip = join("CPU, RAM, GPU load, temperature and fan speed",
    g?.name, g?.utilPct != null && `${g.utilPct}% load`, cell("gpu-extra").textContent);
  const values = [t.cpuUsagePct, t.memoryUsedPct, g?.utilPct, (temp ?? 0) / 95 * 100, g?.fanPct];
  for (const [i, bar] of Array.from(cell("thermal-bars").children).entries()) {
    const pct = Math.min(100, Math.round(values[i] ?? 0));
    bar.style.setProperty("--v", Math.max(0, pct));
    if (pct >= 95) bar.dataset.tone = "danger";
    else if (pct >= 85) bar.dataset.tone = "warning";
    else delete bar.dataset.tone;
  }
}

function storage(t, drives) {
  const { storageUsedBytes: used, storageTotalBytes: total, storageDriveCount: count, warningCount } = t;
  const free = drives.reduce((sum, drive) => sum + (drive.freeBytes ?? 0), 0);
  const pct = total ? Math.min(100, used / total * 100) : 0;
  const shares = cell("storage-shares");
  const [taken, available] = shares.children;
  taken.style.setProperty("--v", pct + "%");
  available.style.setProperty("--v", (total ? Math.min(100 - pct, free / total * 100) : 0) + "%");
  if (warningCount || pct > 85) taken.dataset.tone = "warning";
  else delete taken.dataset.tone;
  const tib = bytes => (bytes / 2 ** 40).toFixed(1);
  const unknown = drives.filter(d => d.usedBytes == null).length;
  const tip = join(`Reported usage · ${tib(used)} TiB used, ${tib(free)} TiB free`,
    unknown && `Usage unavailable for ${unknown} of ${count} drives`);
  shares.setAttribute("aria-label", tip);
  shares.parentElement.dataset.sdTip = tip;
  cell("storage-label").textContent = join(`${count} drive${count === 1 ? "" : "s"}`,
    total && `${unknown === count ? "—" : tib(used)} / ${tib(total)} TiB`,
    warningCount && `${warningCount} alert${warningCount === 1 ? "" : "s"}`);
}

function network(net) {
  const { adapterName, linkSpeedMbps: speed, rxBytesPerSec: down, txBytesPerSec: up } = net ?? {};
  const link = speed >= 1000 ? speed / 1000 + "G" : speed ? speed + "M" : "";
  cell("net-name").textContent = net ? [compact(adapterName), link].join(" ").trim() : "Offline";
  cell("net-name").parentElement.dataset.sdTip = join(adapterName, link, "Download and upload rates");
  const peak = Math.max(down, up);
  const rate = n => peak >= 100000 ? (n / 1e6).toFixed(1) : Math.round(n * 8 / 1000);
  cell("net-rate").textContent = peak >= 128
    ? `↓ ${rate(down)} ↑ ${rate(up)} ${peak >= 100000 ? "MB/s" : "Kbps"}` : "Idle";
}

const bar = document.querySelector(".sd-statusbar");
const details = ["gpu-extra", "ram", "net-name", "storage-shares", "cpu-spark"].map(cell);

function fitBar() {
  for (const node of details) node.hidden = false;
  for (const node of details) {
    if (bar.scrollWidth <= bar.clientWidth) break;
    node.hidden = true;
  }
}

new ResizeObserver(fitBar).observe(bar);

export function statusBar(s) {
  const t = s.telemetry;
  const usage = Math.round(t.cpuUsagePct);
  if (lastSample !== t.timestampMs) {
    lastSample = t.timestampMs;
    samples.push(usage);
    if (samples.length > 12) samples.shift();
    cell("cpu-spark").dataset.values = samples.length === 1 ? `${usage} ${usage}` : samples.join(" ");
  }
  cell("cpu").textContent = `CPU ${usage}%`;
  cell("ram").textContent = `${clock(t)} · RAM ${memory(t)}`;
  cell("cpu").parentElement.dataset.sdTip = `CPU usage and clock · ${cell("ram").textContent}`;
  thermal(t, s.cooling.headers);
  storage(t, s.storage);
  network(t.network);
  fitBar();
}
