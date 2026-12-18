import { assetUrl, preview } from "./rig-ipc.mjs";

export function escape(value) {
  return String(value ?? "").replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

export const join = (...values) => values.filter(Boolean).join(" · ");
export const cap = word => word.charAt(0).toUpperCase() + word.slice(1).replaceAll("_", " ");
const tones = { populated: "success", onboard: "accent", shared_lanes: "warning", added: "success", removed: "danger", updated: "pending", up: "success" };
export const tone = status => tones[status] ? `data-tone="${tones[status]}"` : "";
export const badge = status => `<span class="sd-badge" ${tone(status)}>${escape(cap(status))}</span>`;
export const isStorage = slot => ["dimm2", "m2", "sata", "slimsas"].includes(slot.kind);
export const muted = text => text ? `<p class="sd-muted">${escape(text)}</p>` : "";
export const title = text => `<h3 class="sd-region-title">${escape(text)}</h3>`;
export const empty = text => `<p class="sd-empty">${escape(text)}</p>`;
const head = part => `<div class="sd-split">${title(part.label)}${badge(part.status)}</div>`;
export const card = body => `<article class="sd-card"><div class="sd-card-body sd-stack" style="--gap:12px">${body}</div></article>`;
export const grid = cards => `<div class="sd-grid" style="--min:21rem">${cards.join("")}</div>`;
export const region = (label, body) => `<section class="sd-region"><h2 class="sd-title">${label}</h2>${body}</section>`;
const gigabytes = bytes => bytes ? `${bytes / 2 ** 30} GB` : "";

function capacity(bytes) {
  if (bytes == null) return "";
  const unit = bytes >= 2 ** 40 ? 40 : bytes >= 2 ** 30 ? 30 : 20;
  return `${(bytes / 2 ** unit).toLocaleString(undefined, { maximumFractionDigits: 2 })} ${{ 40: "TiB", 30: "GiB", 20: "MiB" }[unit]}`;
}

function link(part) {
  const { linkGenCurrent: gen, linkWidthCurrent: width, linkWidthMax: max, pciBus: bus } = part;
  const pci = gen || width ? `PCIe${gen ? ` ${gen}.0` : ""}${width ? ` x${width}` : ""}${max && max !== width ? ` / x${max}` : ""}` : "";
  return join(part.busType, part.busSummary || pci, bus != null && `Bus ${bus}`);
}

export function action(label, name, key = "", attrs = "") {
  return `<button type="button" class="sd-btn sd-btn-sm" data-action="${name}" data-key="${escape(key)}" ${attrs}>${label}</button>`;
}

export function showSlot(s, id, label = "Show slot") {
  return s.slots.some(slot => slot.id === id) ? action(label, "show", id) : "";
}

export function photoTools(s, key, target = "") {
  if (!Object.hasOwn(s.photos, key)) return "";
  const { status, productUrl } = s.photos[key];
  return `<div class="sd-cluster">
    ${action("Set photo / link", "media", key, `aria-haspopup="dialog" data-part="${escape(target)}"`)}
    ${productUrl ? action("Product page", "open-link", productUrl, 'data-sd-tip="Open saved product page in browser"') : ""}
    ${status === "fetching" ? '<span class="sd-muted" role="status">Fetching photo…</span>' : action("Refetch", "refetch", key)}
  </div>`;
}

export function photoImage(s, key, name) {
  const url = assetUrl(s, key);
  if (!url) return s.photos[key]?.status === "fetching" ? "" : muted("Photo unavailable");
  return `<img class="sd-pinmap-img" alt="${escape(name)}" src="${escape(url)}" style="object-fit:contain;max-height:180px" width="${s.photos[key].width || 320}" height="${s.photos[key].height || 160}">`;
}

export function photo(s, key, name) {
  if (!key || !Object.hasOwn(s.photos, key)) return "";
  return `<div class="sd-stack" style="--gap:8px">${photoImage(s, key, name)}${photoTools(s, key, name)}</div>`;
}

export function headerReading(h, fallback = "") {
  return `<span class="sd-num" data-header="${escape(h.id)}" data-fallback="${escape(fallback)}"></span>`;
}

function mappedHeaders(s, slot) {
  if (!["fan_header", "rgb_header", "usb_header"].includes(slot.kind) && slot.id !== "front-panel") return "";
  return s.boardHeaders.filter(h => h.slotId === slot.id).map(h =>
    `<div class="sd-split"><div><b>${escape(h.designator)}</b>${muted(h.categoryLabel)}</div>${headerReading(h)}</div>`).join("");
}

function modules(s) {
  const memory = s.memory.slots;
  return `<div class="sd-cluster" role="group" aria-label="Memory slots">
    ${memory.map(m => `<span class="sd-badge" ${m.populated ? 'data-tone="success"' : ""}>${escape(m.locator)} · ${m.populated ? gigabytes(m.capacityBytes) : "Empty"}</span>`).join("")}
    </div>${[...new Set(memory.filter(m => m.populated).map(m => join(m.partNumber, m.configuredMt && `${m.configuredMt} MT/s`)))].map(muted).join("")}`;
}

function volumes(d) {
  return d.driveLetters.map((letter, i) => join(letter, d.volumeLabels[i])).join(" / ");
}

function driveSummary(d) {
  const usage = d.usedPercent == null ? capacity(d.sizeBytes) : `${d.usedPercent}% used`;
  const free = d.freeBytes == null ? "" : ` (${capacity(d.freeBytes)} free)`;
  return join(d.friendlyName || d.model, volumes(d), usage + free);
}

function slotSummary(s, slot) {
  if (slot.driveIndices.length) return slot.driveIndices.map(i => driveSummary(s.storage[i])).join(" / ");
  let detail = slot.detail;
  if (slot.kind === "cpu") detail ||= `${s.cpu.cores} cores / ${s.cpu.threads} threads`;
  if (slot.kind === "ram") detail ||= s.memory.slots.filter(m => m.populated)
    .map(m => join(`${m.locator} ${gigabytes(m.capacityBytes)}`, m.configuredMt && `${m.configuredMt} MT/s`)).join(" / ");
  const fallback = slot.status === "empty" ? "No device detected" : slot.status === "onboard" ? "Built into the motherboard" : "Device details unavailable";
  return join(slot.partTitle, slot.partSubtitle, detail) || fallback;
}

function portSummary(port) {
  return port.devices.map(d => join(d.name, d.detail !== port.controller && d.detail)).join(" / ")
    || port.summary || (port.status === "utility" ? "Board controls" : "No device detected");
}

export function pinTip(s, part, id) {
  const url = part.photoKeys.map(key => assetUrl(s, key)).find(Boolean);
  const meta = join(cap(part.status), part.controller || part.busSummary);
  const body = part.devices ? portSummary(part) : join(slotSummary(s, part), part.note);
  return `<template id="${escape(id)}">
    <div class="sd-tip-head">
      ${url ? `<img class="sd-tip-media" src="${escape(url)}" alt="">` : ""}
      <div><p class="sd-tip-title">${escape(part.label)}</p><p class="sd-tip-meta">${escape(meta)}</p></div>
    </div>
    <p class="sd-tip-body">${escape(body)}</p>
  </template>`;
}

function driveDetails(s, d) {
  const usage = d.usedPercent;
  const labels = volumes(d);
  const parts = d.partitions.map(p => `<li>${capacity(p.sizeBytes)} · ${escape(p.kind || p.typeGuid)}</li>`);
  return `<div class="sd-stack" style="--gap:8px">
    ${title(d.friendlyName || d.model)}
    ${muted(join(d.model !== d.friendlyName && d.model, link(d), capacity(d.sizeBytes)))}
    ${photo(s, d.photoKey, d.friendlyName)}
    ${labels ? `<b>${escape(labels)}</b>` : ""}
    ${usage == null ? "" : `<div class="sd-progress" role="progressbar" aria-label="Space used" aria-valuenow="${usage}" style="--value:${usage}" ${usage >= 85 ? 'data-tone="warning"' : ""}></div>
      ${muted(`${usage}% used · ${capacity(d.freeBytes)} free of ${capacity(d.usedBytes + d.freeBytes)}`)}`}
    ${parts.length ? `<ul class="sd-stack" aria-label="Partitions" style="--gap:4px">${parts.join("")}</ul>` : ""}
  </div>`;
}

export function slotCard(s, slot, show = false) {
  const drives = slot.driveIndices.map(i => s.storage[i]);
  const keys = new Set(slot.photoKeys);
  if (slot.kind === "ram") for (const m of s.memory.slots) if (m.populated) keys.add(m.photoKey);
  for (const d of drives) keys.delete(d.photoKey);
  const gpu = s.gpus.find(g => g.slotId === slot.id);
  const headers = mappedHeaders(s, slot);
  const detail = slot.kind === "cpu" ? join(slot.detail || `${s.cpu.cores} cores / ${s.cpu.threads} threads`, s.cpu.maxMhz && `${s.cpu.maxMhz} MHz`) : slot.detail;
  return card(`${head(slot)}
    ${!drives.length && slot.partTitle ? title(slot.partTitle) : ""}
    ${muted(join(gpu ? link(gpu) : drives.length && slot.kind !== "sata" ? "" : slot.busSummary, !drives.length && slot.partSubtitle))}
    ${slot.kind === "ram" ? modules(s) : headers && ["fan_header", "rgb_header"].includes(slot.kind) ? "" : muted(detail)}
    ${headers}
    ${slot.status === "empty" ? muted("No device detected") : ""}
    ${[...keys].map(key => {
      const device = slot.kind === "usb_header" && s.usbControllers.flatMap(g => g.devices).find(d => d.photoKey === key);
      return photo(s, key, device?.name || slot.partTitle || slot.label);
    }).join("")}
    ${drives.map(d => driveDetails(s, d)).join("")}
    ${slot.note ? `<p class="sd-muted">${escape(slot.note)}</p>` : ""}
    ${show ? `<div class="sd-cluster">${showSlot(s, slot.id, "Show on board")}</div>` : ""}`);
}

export function portCard(s, port) {
  const names = new Set(port.devices.map(d => d.detail));
  const controller = port.controller || [...names].filter(Boolean).join(", ");
  return card(`${head(port)}${muted(controller)}
    ${port.devices.map(d => `<div class="sd-stack" style="--gap:8px">${title(d.name)}${muted(d.detail !== controller && d.detail)}${photo(s, d.photoKey, d.name)}</div>`).join("")}
    ${port.devices.length ? "" : muted(portSummary(port))}
    ${title("Overview")}
    ${muted(join(`${s.rearPorts.filter(p => p.status === "populated").length} populated groups`, `${s.monitors.length} displays`, `${s.usbControllers.reduce((n, group) => n + group.devices.length, 0)} USB devices`))}`);
}

export function updateStats(root, stats) {
  root.querySelectorAll(".sd-stat").forEach((stat, i) => {
    const [, value, detail] = stats[i];
    const main = stat.querySelector(".sd-stat-value");
    const sub = stat.querySelector(".sd-stat-sub");
    if (main.textContent !== (value || "Unknown")) main.textContent = value || "Unknown";
    if (sub.textContent !== detail) sub.textContent = detail;
  });
}

export function statsGrid(stats) {
  return `<div class="sd-grid" style="--min:max(10rem,22%)">
    ${stats.map(([label, value, detail]) => `<div class="sd-stat sd-stat-sm">
      <span class="sd-stat-label">${escape(label)}</span><span class="sd-stat-value">${escape(value || "Unknown")}</span>
      <span class="sd-stat-sub">${escape(detail)}</span></div>`).join("")}</div>`;
}

export function summary(s) {
  const gpu = s.gpus.find(g => !g.isIntegrated) ?? s.gpus[0];
  const speed = s.memory.slots.find(m => m.populated && m.configuredMt)?.configuredMt;
  const open = kind => s.slots.filter(slot => slot.kind === kind && slot.status === "empty").length;
  const sata = s.slots.find(slot => slot.kind === "sata");
  const openSata = sata?.detail?.match(/^([0-9]+) of [0-9]+ SATA ports open/)?.[1]
    ?? (sata?.label === "SATA6G_1–4" ? Math.max(0, 4 - sata.driveIndices.length) : null);
  const stats = [
    ["Motherboard", s.board.product, join(s.board.biosVersion && `BIOS ${s.board.biosVersion}`, s.board.formFactorGuess)],
    ["CPU & memory", s.cpu.name, join(s.cpu.threads && `${s.cpu.cores} cores / ${s.cpu.threads} threads`, gigabytes(s.memory.totalBytes), speed && `${speed} MT/s`)],
    ["Graphics", gpu?.displayName, gpu && link(gpu)],
    ["Storage & open slots", join(`${s.storage.length} drives`, capacity(s.storage.reduce((sum, drive) => sum + drive.sizeBytes, 0))),
      join("Open", `${open("m2") + open("dimm2")} M.2`, `${open("pcie")} PCIe`, openSata != null && `${openSata} SATA`)],
  ];
  return `<section class="sd-region" aria-label="System summary">
    ${statsGrid(stats)}
    ${s.alerts.length ? `<div class="sd-stack" style="--gap:8px">${s.alerts.map(a => `<div class="sd-banner" data-tone="${a.severity === "warning" ? "warning" : "pending"}">
      <b>${escape(a.title)}</b><span>${escape(a.detail)}</span>
      <div class="sd-banner-actions">${showSlot(s, a.slotId)}</div></div>`).join("")}</div>` : ""}
    </section>`;
}

export function storage(s) {
  const drives = s.slots.filter(isStorage).map(slot => slotCard(s, slot, true));
  s.storage.forEach((drive, index) => {
    if (!s.slots.some(slot => slot.driveIndices.includes(index))) drives.push(card(driveDetails(s, drive)));
  });
  const components = s.slots.filter(slot => !isStorage(slot) && slot.kind !== "pcie").map(slot => slotCard(s, slot, true));
  for (const g of s.gpus) {
    const displays = s.monitors.filter(m => m.parentGpu === g.displayName);
    components.push(card(`${title(g.displayName)}${muted(join(g.isIntegrated ? "Integrated" : link(g), g.vramBytes && capacity(g.vramBytes)))}
      ${photo(s, g.photoKey, g.displayName)}
      ${displays.map(m => muted(join(m.model, m.outputTech))).join("") || muted("No active displays")}
      <div class="sd-cluster">${showSlot(s, g.slotId, "Show on board")}</div>`));
  }
  return region("Storage and M.2 slots", grid(drives)) + region("Core components and GPU outputs", grid(components));
}

export function devicePath(value) {
  return escape(value).replaceAll("#", "#<wbr>").replaceAll(")", ")<wbr>").replaceAll(String.fromCharCode(92), String.fromCharCode(92) + "<wbr>");
}

export function table(label, headers, rows) {
  return `<div class="sd-table-wrap"><table class="sd-table" data-stack aria-label="${escape(label)}">
    <thead><tr>${headers.map(h => `<th scope="col">${h}</th>`).join("")}</tr></thead>
    <tbody>${rows.map(row => `<tr>${row.map((value, i) => `<td data-label="${headers[i]}">${value}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`;
}

export function connections(s) {
  const displays = s.monitors.map(m => card(`${title(m.model)}
    ${muted(join(m.parentGpu, m.isIgpu ? "Integrated" : m.parentGpu && "Discrete", m.outputTech))}
    ${muted(m.serial && `Serial ${m.serial}`)}${photo(s, m.photoKey, m.model)}`));
  const groups = { cpu: "Direct CPU USB", usb4: "USB4 / Thunderbolt", chipset: "Chipset rear USB", internal: "Internal headers" };
  const usb = s.usbControllers.map(g => `<div class="sd-region">
    ${title(groups[g.kind] || g.name)}
    ${table(g.name, ["Device", "Hub", "Location"], g.devices.map(d => [escape(d.name), devicePath(d.parent), devicePath(d.location)]))}
    </div>`).join("");
  const adapters = s.network.map(n => [escape(join(n.name, n.isWifi && n.name !== "Wi-Fi" && "Wi-Fi")), escape(n.description),
    n.linkSpeedMbps ? n.linkSpeedMbps >= 1000 ? `${n.linkSpeedMbps / 1000} Gbps` : `${n.linkSpeedMbps} Mbps` : "—", badge(n.status)]);
  return region("Connected monitors", displays.length ? grid(displays) : empty("No active monitors"))
    + region("USB topology", muted("Windows reports controllers and hubs. Devices in a group may use any matching rear jack.") + (usb || empty("No USB devices reported")))
    + region("Network adapters", adapters.length ? table("Network adapters", ["Adapter", "Controller", "Speed", "Status"], adapters) : empty("No adapters reported"));
}

export function live(s) {
  const monitor = preview ? "Preview · Sample events" : "Live · Win32 device watcher";
  const rows = s.recentChanges.map(event => [
    escape(new Date(event.timestampMs).toLocaleString()), badge(event.kind),
    escape(({ gpu: "GPU", usb: "USB" })[event.category] || cap(event.category)), escape(event.summary), showSlot(s, event.slotId),
  ]);
  return region("Hardware monitor", `<div class="sd-split">
    <div class="sd-cluster"><span class="sd-badge" data-tone="${preview ? "pending" : "success"}">${monitor}</span>
    ${muted(`Last scan ${new Date(s.scannedAtMs).toLocaleString()} · ${s.scanDurationMs} ms`)}</div>
    <div class="sd-cluster">${action("Rescan now", "rescan", "", 'data-sd-tip="Check for hardware changes"')}${action("Fetch missing photos", "lookup")}</div></div>`)
    + region("Recent changes", rows.length ? table("Recent changes", ["Local time", "Change", "Category", "Device", "Location"], rows)
      : empty("Plug or unplug a USB device, monitor, drive, or network cable to see live updates here."));
}
