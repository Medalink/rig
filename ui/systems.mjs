import { card, empty, escape, grid, headerReading, join, muted, photo, region, showSlot, statsGrid, table, title, updateStats } from "./hardware.mjs";
import { clock, memory } from "./navigation.mjs";

function uptime(seconds) {
  const days = Math.floor(seconds / 86400);
  return [days && `${days}d`, `${Math.floor(seconds / 3600) % 24}h`, `${Math.floor(seconds / 60) % 60}m`].filter(Boolean).join(" ");
}

function powerSource(p) {
  return join(p.acOnline == null ? "" : p.acOnline ? "AC online" : "AC offline",
    p.batteryPercent != null && `Battery ${p.batteryPercent}%`, p.batteryCharging && "Charging",
    p.batteryRuntimeMins != null && `${p.batteryRuntimeMins} min remaining`) || "Unknown";
}

function stats(s) {
  const { firmware: f, power } = s.systems;
  const t = s.telemetry;
  const speed = s.memory.slots.find(m => m.populated && m.configuredMt)?.configuredMt;
  return [
    ["CPU & clock", join(`${Math.round(t.cpuUsagePct)}%`, clock(t)), `${s.cpu.cores} cores / ${s.cpu.threads} threads`],
    ["Memory", memory(t), join(`${Math.round(t.memoryUsedPct)}% used`, speed && `${speed} MT/s`)],
    ["Firmware & security", join(f.biosVersion && `BIOS ${f.biosVersion}`, f.smbiosVersion && `SMBIOS ${f.smbiosVersion}`),
      join(f.tpmPresent && (f.tpmName.includes("2.0") ? "TPM 2.0" : "TPM"), `Secure Boot ${f.secureBoot == null ? "unknown" : f.secureBoot ? "on" : "off"}`)],
    ["Power & uptime", f.powerPlan, join(powerSource(power), uptime(t.uptimeSecs))],
  ];
}

function topology(s) {
  const rows = s.systems.pcieDevices.map(d => [
    escape(d.category), escape(d.name), escape(d.bus ?? "—"), escape([d.vendorId, d.deviceId].filter(Boolean).join(":") || "—"),
    escape(d.linkSummary || "—"), showSlot(s, d.slotId, "Show on board"),
  ]);
  return rows.length ? table("PCIe devices", ["Category", "Device", "Bus", "PCI ID", "Link", "Board"], rows) : empty("No PCIe devices reported");
}

function audio(s) {
  const { controllers, endpoints, frontHeader } = s.systems.audio;
  const cards = controllers.map(d => card(title(d.name) + muted(join(d.manufacturer, d.bus, d.status)) + photo(s, d.photoKey, d.name)));
  const chips = endpoints.map(name => `<span class="sd-badge">${escape(name)}</span>`).join("");
  return (cards.length ? grid(cards) : empty("No audio controllers reported"))
    + title("Active Windows audio endpoints")
    + `<div class="sd-cluster">${frontHeader ? `<span class="sd-badge" data-tone="accent">${escape(frontHeader)}</span>` : ""}
      ${chips || muted("No active endpoints")}</div>`;
}

function firmware(s) {
  const { firmware: f, power: p } = s.systems;
  const state = flag => flag == null ? "Unknown" : flag ? "Enabled" : "Disabled";
  const fields = [
    ["BIOS vendor", f.biosVendor], ["BIOS version", f.biosVersion], ["BIOS date", f.biosDate],
    ["SMBIOS version", f.smbiosVersion], ["Chassis", f.chassisType], ["Secure Boot", state(f.secureBoot)],
    ["TPM", f.tpmPresent ? f.tpmName || "Detected" : "Not detected"], ["VBS / HVCI", state(f.vbsEnabled)],
    ["Active power plan", f.powerPlan], ["AC / battery", powerSource(p)],
  ].map(([name, value]) => [name, escape(value || "Unknown")]);
  fields.push(["Uptime", '<span class="sd-num" id="uptime"></span>']);
  const ups = p.upsDevices.map(d => card(title(d.name) + muted(join(d.vendor, d.detail)) + photo(s, d.photoKey, d.name)));
  return table("Firmware, security and power", ["Setting", "Value"], fields) + (ups.length ? grid(ups) : "");
}

export function systems(s) {
  const rows = s.systems.internalHeaders.map(h => [
    escape(h.designator), escape(h.categoryLabel), h.connectedSummary ? escape(h.connectedSummary) + " " + headerReading(h) : headerReading(h, "—"),
    showSlot(s, h.slotId, "Show on board"),
  ]);
  return statsGrid(stats(s))
    + region("PCIe bus & chipset topology", topology(s))
    + region("Onboard audio & endpoints", audio(s))
    + region("Firmware, security & power", firmware(s))
    + region("Motherboard internal headers", rows.length ? table("SMBIOS Type 8 headers", ["Header", "Category", "Detail", "Board"], rows)
      : empty("No internal headers reported"));
}

export function updateSystems(root, s) {
  updateStats(root, stats(s));
  root.querySelector("#uptime").textContent = uptime(s.telemetry.uptimeSecs);
}
