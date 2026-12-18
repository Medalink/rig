import { toast } from "./signal/signal.js";
import { drawing, schematic } from "./schematic.mjs";

const GiB = 2 ** 30;
const rect = ([x, y, w, h]) => ({ x, y, w, h });
const gpu = "NVIDIA GeForce RTX 5090";
const integrated = "AMD Radeon Graphics";
const cpu = "AMD Ryzen 9 9950X3D";
const ram = "G.Skill Trident Z5 Neo";
const disk = "Samsung 9100 PRO";
const idleLink = "PCIe 5.0 x4 (idle Gen 1)";
const display = "Corsair XENEON EDGE";

function slot(id, label, kind, area, partTitle = "", photoKey, busSummary = "", driveIndices = [], note) {
  const status = note ? "shared_lanes" : partTitle ? "populated" : "empty";
  return { id, label, kind, rect: rect(area), status, partTitle, busSummary, driveIndices, note,
    photoKeys: photoKey ? [photoKey] : [] };
}

function port(id, label, kind, area, controller, devices = [], extras = []) {
  return { id, label, kind, rect: rect(area), controller, devices, extraRects: extras.map(rect),
    status: devices.length ? "populated" : "empty", photoKeys: devices.map(d => d.photoKey).filter(Boolean) };
}

function readings(storage) {
  const timestampMs = Date.now();
  const load = Math.round(31 + 19 * Math.sin(timestampMs / 4200));
  const rpm = 750 + load * 8;
  const temp = 40 + Math.round(load / 3);
  const sensorSources = ["HWiNFO64", "NVIDIA NVML", "Windows System"];
  const sensors = [
    ["Motherboard", "CPU Fan", rpm, "RPM", "fan_rpm", "cpu-fan"],
    ["Motherboard", "Pump", 2450, "RPM", "fan_rpm", "pump"],
    ["Motherboard", "Coolant", 32, "°C", "temperature", "probe"],
    ["Motherboard", "CPU core", 1.24, "V", "voltage"],
    [gpu, "GPU Core", temp, "°C", "temperature"],
    [gpu, "GPU Fan", 31, "%", "fan_pct"],
    [gpu, "GPU Power", 67 + load, "W", "power"],
    [gpu, "GPU Core Clock", 2205, "MHz", "clock"],
    [gpu, "GPU Load", load, "%", "load"],
  ].map(([group, label, value, unit, kind, headerId]) => ({ group, label, value, unit, kind, headerId, source: sensorSources[Number(group === gpu)] }));
  return {
    timestampMs, cpuUsagePct: load, cpuFreqMhz: 4300 + load * 10, uptimeSecs: 188000 + Math.floor(timestampMs / 1000) % 86400,
    memoryUsedBytes: 24 * GiB, memoryTotalBytes: 64 * GiB, memoryUsedPct: 37.5,
    gpu: { name: gpu, tempC: temp, fanPct: 31, powerWatts: 67 + load, powerLimitWatts: 600, clockMhz: 2205, memClockMhz: 14001,
      vramUsedBytes: 8 * GiB, vramTotalBytes: 32 * GiB, utilPct: load },
    network: { adapterName: "Ethernet", linkSpeedMbps: 10000, rxBytesPerSec: load * 50000, txBytesPerSec: load * 12000 },
    storageUsedBytes: storage.reduce((sum, d) => sum + (d.usedBytes ?? 0), 0),
    storageTotalBytes: storage.reduce((sum, d) => sum + d.sizeBytes, 0), storageDriveCount: storage.length, warningCount: 1,
    sensors, sensorSources, hottestTempC: temp, hottestLabel: "GPU Core", liveFanCount: 3,
  };
}

function boardDetails(storage) {
  const telemetry = readings(storage);
  const boardHeaders = [
    ["cpu-fan", "CPU_FAN", "fan", "CPU fan", "cooling-top", "Radiator"],
    ["cpu-opt", "CPU_OPT", "fan", "Optional CPU fan", "cooling-top"],
    ["pump", "W_PUMP+", "pump", "Water pump", "cooling-right"],
    ["probe", "T_SENSOR", "thermal_sensor", "Thermal probe", "cooling-right"],
    ["usb", "USB_1213", "usb", "USB 2.0", "usb-1213", "Corsair iCUE LINK"],
    ["audio", "F_AUDIO", "audio", "Front audio", "front-panel"],
    ["panel", "F_PANEL", "front_panel", "Front panel", "front-panel"],
    ...[1, 2, 3, 4].map(i => [`argb-${i}`, `ADD_GEN2_${i}`, "rgb", "5V Addressable RGB", "argb"]),
  ].map(([id, designator, kind, categoryLabel, slotId, connectedSummary]) => ({ id, designator, kind, categoryLabel, slotId, connectedSummary }));
  const cooling = {
    headers: boardHeaders.filter(h => ["fan", "pump", "thermal_sensor"].includes(h.kind)),
    rgbHeaders: boardHeaders.filter(h => h.kind === "rgb"), sensorSources: telemetry.sensorSources,
    controllers: [
      { name: "iCUE LINK", vendor: "Corsair", kind: "fan_controller", bus: "USB", location: "Port 5", photoKey: "hub", headerSlotId: "usb-1213", software: "iCUE" },
      { name: display, vendor: "Corsair", kind: "lcd_display", bus: "USB", location: "Port 3", photoKey: "edge", software: "iCUE" },
    ],
    activeSoftware: ["iCUE", "HWiNFO64"],
  };
  const systems = {
    internalHeaders: boardHeaders,
    pcieDevices: [
      { category: "Graphics", name: gpu, bus: 1, vendorId: "10DE", deviceId: "2B85", linkSummary: "PCIe 5.0 x8", slotId: "pciex16-1" },
      { category: "Storage", name: disk, bus: 2, vendorId: "144D", deviceId: "A80D", linkSummary: "PCIe 5.0 x4", slotId: "m-2-1" },
      { category: "Network", name: "Marvell AQtion", bus: 11, vendorId: "1D6A", deviceId: "14C0", linkSummary: "PCIe 4.0 x2" },
    ],
    audio: {
      controllers: [{ name: "Yeti", manufacturer: "Blue", bus: "USB", status: "OK", photoKey: "yeti" },
        { name: "Realtek USB Audio", manufacturer: "Realtek", bus: "USB", status: "OK" }],
      endpoints: ["Speakers (Realtek)", "Microphone (Yeti)"], frontHeader: "F_AUDIO",
    },
    firmware: { biosVendor: "American Megatrends", biosVersion: "1605", biosDate: "06/15/2026", smbiosVersion: "3.6",
      chassisType: "Desktop", secureBoot: true, tpmPresent: true, tpmName: "Trusted Platform Module 2.0", vbsEnabled: true, powerPlan: "Balanced" },
    power: { acOnline: true, upsDevices: [{ name: "PR1500LCD", vendor: "CyberPower", detail: "1500 VA", photoKey: "ups" }] },
  };
  return { telemetry, boardHeaders, cooling, systems };
}

function inventory() {
  const now = Date.now();
  const slots = [
    slot("cpu", "CPU", "cpu", [40, 20, 21, 24], cpu, "cpu", "AM5"),
    slot("ram", "DIMM", "ram", [68, 8, 12, 46], ram, "ram", "DDR5"),
    slot("dimm2", "DIMM.2", "dimm2", [85, 12, 6, 43], "WD Black SN850X", "wd", "DIMM.2", [1]),
    slot("m-2-1", "M.2_1", "m2", [15, 57, 46, 7], disk, "ssd", "PCIe 5.0 x4", [0]),
    slot("pciex16-1", "PCIEX16_1", "pcie", [18, 66, 36, 4], gpu, "gpu", "PCIe 5.0 x8", [], "Shares CPU lanes with M.2_2."),
    slot("m-2-2", "M.2_2", "m2", [16, 73, 41, 6], "Crucial T705", "crucial", idleLink, [2], "Shares CPU lanes with PCIEX16_1."),
    slot("m-2-3", "M.2_3", "m2", [16, 81, 41, 6]),
    slot("pciex16-2", "PCIEX16_2", "pcie", [18, 91, 36, 4]),
    { ...slot("sata", "SATA6G_1–4", "sata", [94.5, 71.5, 5, 9.5], "Samsung 870 EVO", "sata", "SATA 6 Gb/s", [3]), detail: "3 of 4 SATA ports open" },
    slot("usb-1213", "USB_1213", "usb_header", [55.2, 95, 6.2, 4.2], "Corsair iCUE LINK", "hub"),
    slot("slimsas", "SLIMSAS", "slimsas", [62.8, 93.8, 5.4, 4.8]),
    slot("usb-1415", "USB_1415", "usb_header", [69.8, 95, 6.2, 4.2]),
    { ...slot("cooling-top", "CPU fans", "fan_header", [40, 4, 18, 5]), status: "onboard" },
    { ...slot("cooling-right", "Pump & probe", "fan_header", [87, 59, 10, 6]), status: "onboard" },
    { ...slot("argb", "ARGB", "rgb_header", [78, 94, 10, 5]), status: "onboard" },
    { ...slot("front-panel", "Front panel", "usb_header", [90, 94, 9, 5]), status: "onboard" },
    { ...slot("lcd", "5″ LCD", "lcd", [3, 7, 25, 45]), status: "onboard" },
  ];
  const monitors = [
    { model: "Alienware AW3423DW", parentGpu: gpu, outputTech: "DisplayPort", serial: "AW3423-101", photoKey: "alienware", isIgpu: false },
    { model: display, parentGpu: integrated, outputTech: "USB-C / DP Alt Mode", serial: "XE-202", photoKey: "edge", isIgpu: true },
  ];
  const usbControllers = [
    ["cpu", "AMD USB 3.2", "Logitech MX Master 3S", "mouse"],
    ["usb4", "USB4 host router", display, "edge"],
    ["chipset", "X870E USB 3.2", "Keychron Q1", "keyboard"],
    ["internal", "USB 2.0", "Corsair iCUE LINK", "hub"],
  ].map(([kind, name, device, photoKey], i) => ({
    kind, name, devices: [{ name: device, photoKey, parent: `USB root hub ${i + 1}`, location: `Port ${i + 2}` }],
  }));
  const rearPorts = [
    { ...port("utility", "BIOS FlashBack", "utility", [5, 30, 10, 44], "Firmware"), status: "utility" },
    port("hdmi", "HDMI", "hdmi", [17, 50, 6, 35], integrated),
    port("c1", "USB4 #1", "usb4", [26.2, 72, 8.5, 15], integrated, [{ name: display, detail: "DisplayPort Alt Mode", photoKey: "edge" }]),
    port("c2", "USB4 #2", "usb4", [39.2, 72, 8.5, 15], "USB4"),
    port("lan10", "10G LAN", "lan", [38.5, 26, 10.5, 22], "Marvell AQtion", [{ name: "Ethernet", detail: "10 Gbps" }]),
    port("lan5", "5G LAN", "lan", [52, 26, 10.5, 22], "Realtek 5G"),
    port("cluster", "USB 10G", "usb", [26.2, 19, 8.5, 48], "CPU and chipset",
      [0, 2].map(i => ({ ...usbControllers[i].devices[0], detail: usbControllers[i].name })), [[39.2, 53, 9.6, 14.5], [52, 53, 9.6, 34], [69, 19, 8.8, 68]]),
    port("radio", "Wi-Fi", "wifi", [81, 18, 6, 64], "MediaTek Wi-Fi 7"),
    port("audio", "Audio", "audio", [90, 21, 6, 65], "Realtek USB Audio"),
  ];
  const storage = [
    [disk, "MZ-VAP2T0", "ssd", 1863, 5, "C:", "Windows", 58],
    ["WD Black SN850X", "WDS100T2X0E", "wd", 931.5, 4],
    ["Crucial T705", "CT2000T705SSD3", "crucial", 1863, 5, "D:", "Projects", 87],
    ["Samsung 870 EVO", "MZ-77E1T0", "sata", 931.5, null, "F:", "Archive", 32],
  ].map(([friendlyName, model, photoKey, size, gen, letter, label, usedPercent], diskNumber) => ({
    friendlyName, model, photoKey, sizeBytes: size * GiB, diskNumber, busType: gen ? "NVMe" : "SATA",
    pciBus: gen ? diskNumber + 2 : null, linkGenCurrent: photoKey === "crucial" ? 1 : gen, linkWidthCurrent: gen && 4,
    linkGenMax: gen, linkWidthMax: gen && 4, busSummary: photoKey === "crucial" ? idleLink : "",
    driveLetters: letter ? [letter] : [], volumeLabels: label ? [label] : [], usedPercent,
    usedBytes: letter && size * GiB * usedPercent / 100, freeBytes: letter && size * GiB * (100 - usedPercent) / 100,
    partitions: letter ? [] : [{ number: 1, sizeBytes: 2 * GiB, kind: "EFI" }, { number: 2, sizeBytes: 929.5 * GiB, kind: "Linux x86-64 root (/)" }],
  }));
  return {
    scannedAtMs: now, scanDurationMs: 248, hostname: "Preview",
    board: { product: "ROG Crosshair X870E Extreme", biosVersion: "1605", formFactorGuess: "E-ATX", photoKey: "board", rearIoPhotoKey: "rear" },
    layoutMeta: { boardKey: "preview", source: "verified", calibrated: false },
    cpu: { name: cpu, cores: 16, threads: 32, socket: "AM5", photoKey: "cpu" },
    memory: { totalBytes: 64 * GiB, slots: ["A1", "A2", "B1", "B2"].map(locator => ({
      locator, populated: locator.endsWith("2"), capacityBytes: 32 * GiB, displayName: ram, configuredMt: 6000, photoKey: "ram",
    })) },
    gpus: [
      { displayName: gpu, slotId: "pciex16-1", linkGenCurrent: 5, linkWidthCurrent: 8, linkWidthMax: 16, photoKey: "gpu" },
      { displayName: integrated, isIntegrated: true, photoKey: "cpu" },
    ],
    storage, slots, rearPorts, monitors, usbControllers, ...boardDetails(storage),
    network: [
      { name: "Ethernet", description: "Marvell AQtion", linkSpeedMbps: 10000, status: "up" },
      { name: "Ethernet 2", description: "Realtek 5G", linkSpeedMbps: 0, status: "disabled" },
      { name: "Wi-Fi", description: "MediaTek Wi-Fi 7", isWifi: true, linkSpeedMbps: 0, status: "disconnected" },
    ],
    alerts: [{ severity: "warning", title: "GPU running at x8 of x16", detail: "M.2_2 shares lanes with PCIEX16_1.", slotId: "pciex16-1" }],
    recentChanges: [
      { timestampMs: now - 30000, kind: "added", category: "monitor", summary: display },
      { timestampMs: now - 120000, kind: "updated", category: "storage", summary: "Crucial T705 · 87% full", slotId: "m-2-2" },
      { timestampMs: now - 300000, kind: "removed", category: "usb", summary: "USB flash drive" },
    ],
  };
}

function illustration(key) {
  const paths = {
    cpu: "M100 14h120v132H100zM110 25h100v110H110zM120 36h18l-18 18z",
    gpu: "M20 37h280v86H20zM30 124v10h160v-10M12 25v113M12 45h8",
    ram: "M20 43h280v64H20zM30 107v8h116v-8m12 0v8h132v-8M30 52h260",
    monitor: "M36 10h248v115H36zM44 18h232v98H44zM154 126v18h-42m54-18v18h42",
    keyboard: "M18 40h284v80H18zM28 54h264M28 70h264M28 86h264M80 103h160",
    mouse: "M120 78Q120 12 160 12T200 78Q200 148 160 148T120 78M160 12v60M120 72h80",
    hub: "M71 22h178v116H71zM81 32h158v96H81zM95 64h18v32H95zM207 64h18v32h-18z",
    sata: "M70 16h180v128H70zM82 26h156v108H82zM92 48h136M92 60h136M118 134v10M196 134v10",
    disk: "M20 48h280v64H20zM29 54v52M44 60h55v40H44zM110 60h55v40h-55zM177 60h55v40h-55z",
  };
  const shape = ["edge", "alienware"].includes(key) ? "monitor" : key;
  const fans = [72, 160, 248].map(x => `<circle cx="${x}" cy="80" r="35"/><circle cx="${x}" cy="80" r="12"/>`).join("");
  return drawing(320, 160, `<g opacity=".62"><path d="${paths[shape] ?? paths.disk}"/>${key === "gpu" ? fans : ""}</g>`);
}

export function previewRig(change) {
  const s = inventory();
  const { slots, rearPorts, layoutMeta } = structuredClone(s);
  const keys = ["board", "rear", "cpu", "gpu", "ram", "ssd", "wd", "sata", "crucial", "alienware", "edge", "hub", "mouse", "keyboard", "yeti", "ups"];
  function photo(key) {
    const url = key === "board" ? schematic(slots, false) : key === "rear" ? schematic(rearPorts, true) : illustration(key);
    return { status: "cached", url, productUrl: s.photos?.[key]?.productUrl ?? null };
  }
  s.photos = Object.fromEntries(keys.map(key => [key, photo(key)]));
  s.photos.gpu.productUrl = "https://www.nvidia.com/en-us/geforce/graphics-cards/50-series/rtx-5090/";
  s.photos.hub.productUrl = "https://www.corsair.com/us/en/s/icue-link";
  function https(url) {
    if (new URL(url).protocol !== "https:") throw new Error("Use an HTTPS URL.");
    return url;
  }
  return async (command, { key, layout, bytes, url, productUrl }) => {
    switch (command) {
      case "get_telemetry": return s.telemetry = readings(s.storage);
      case "set_product_link":
        s.photos[key].productUrl = url == null ? null : https(url);
        return s.photos[key];
      case "open_product_link": return toast(`Preview · ${https(url)}`);
      case "set_photo_from_url": {
        const page = new URL(https(url));
        if (!/\.(png|jpe?g|webp)$/i.test(page.pathname)) {
          s.photos[key].productUrl = url;
          throw new Error("Product link saved. Preview mode needs a direct image URL or a local image.");
        }
        return s.photos[key] = { ...photo(key), manual: true, sourceUrl: url };
      }
      case "get_snapshot":
        for (const [id, asset] of Object.entries(s.photos)) {
          if (asset.status === "cached" && !asset.manual) s.photos[id] = photo(id);
        }
        return structuredClone(s);
      case "rescan_hardware": {
        s.scannedAtMs = Date.now();
        const event = { kind: "updated", category: "gpu", summary: gpu, slotId: "pciex16-1", timestampMs: s.scannedAtMs };
        s.recentChanges = [event, ...s.recentChanges].slice(0, 50);
        change(event);
        break;
      }
      case "save_board_layout":
        for (const slot of s.slots) slot.rect = layout.slots[slot.id];
        for (const port of s.rearPorts) {
          port.rect = layout.rearPorts[port.id];
          port.extraRects = layout.extraRects[port.id];
        }
        s.layoutMeta = { ...layoutMeta, source: "custom", calibrated: true };
        break;
      case "reset_board_layout": Object.assign(s, structuredClone({ slots, rearPorts, layoutMeta })); break;
      case "clear_photo_cache":
        for (const id of keys) s.photos[id] = { status: "missing" };
        break;
      case "lookup_photos":
        for (const id of keys) if (!s.photos[id].url) s.photos[id] = photo(id);
        break;
      case "refresh_part_photo": return s.photos[key] = photo(key);
      case "set_custom_photo": {
        const link = productUrl ? https(productUrl) : s.photos[key].productUrl;
        const blob = new Blob([new Uint8Array(bytes)]);
        const bitmap = await createImageBitmap(blob);
        const { width, height } = bitmap;
        bitmap.close();
        if (Math.min(width, height) < 80 || width * height > 40000000) throw new Error("Use an image at least 80 px per side and up to 40 MP.");
        const url = await new Promise((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(reader.result);
          reader.onerror = () => reject(reader.error);
          reader.readAsDataURL(blob);
        });
        return s.photos[key] = { status: "cached", url, manual: true, productUrl: link, width, height };
      }
      default: throw new Error("Unknown preview action");
    }
    return structuredClone(s);
  };
}
