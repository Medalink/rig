import { assetUrl } from "./rig-ipc.mjs";
import { schematic } from "./schematic.mjs";
import { action, cap, connections, escape, isStorage, photoTools, pinTip, portCard, slotCard, tone } from "./hardware.mjs";

export const compactMap = matchMedia("(width < 56rem), (pointer: coarse)");
const filters = ["All", "Storage & M.2", "Core & PCIe", "Cooling", "Headers"];
const category = part => isStorage(part) ? 1 : ["cpu", "ram", "pcie"].includes(part.kind) ? 2 : part.kind === "fan_header" ? 3 : 4;

export function pinState() {
  return { selected: null, filter: 0, editing: false, edits: new Map(), undoStack: [], redoStack: [] };
}

function position(state, part, index) {
  return state.edits.get(part.id)?.[index] ?? (index ? part.extraRects[index - 1] : part.rect);
}

export function layout(s, maps) {
  const collect = (parts, read) => Object.fromEntries(parts.map(p => [p.id, read(p)]));
  const rear = maps["rear-io"];
  return {
    slots: collect(s.slots, p => position(maps.board, p, 0)),
    rearPorts: collect(s.rearPorts, p => position(rear, p, 0)),
    extraRects: collect(s.rearPorts, p => p.extraRects.map((_, i) => position(rear, p, i + 1))),
  };
}

const axes = ["x", "y", "w", "h"];
const sameRect = (a, b) => axes.every(key => a[key] === b[key]);

export function changePin(state, part, { spot, x, y, w, h }) {
  const index = Number(spot.dataset.index);
  const rect = { x, y, w: Math.min(w, 100 - x), h: Math.min(h, 100 - y) };
  if (sameRect(position(state, part, index), rect)) return;
  state.undoStack.push(state.edits);
  if (state.undoStack.length > 100) state.undoStack.shift();
  state.redoStack.length = 0;
  state.edits = new Map(state.edits);
  const rects = [...(state.edits.get(part.id) ?? [])];
  const original = index ? part.extraRects[index - 1] : part.rect;
  rects[index] = sameRect(original, rect) ? undefined : rect;
  if (rects.some(Boolean)) state.edits.set(part.id, rects);
  else state.edits.delete(part.id);
}

export function restorePins(root, state, parts, action) {
  const { undoStack, redoStack } = state;
  const [from, to] = action === "undo" ? [undoStack, redoStack] : [redoStack, undoStack];
  if (!from.length) return;
  to.push(state.edits);
  state.edits = from.pop();
  for (const spot of root.querySelectorAll(".sd-pinmap-spot")) {
    const part = parts.find(p => p.id === spot.dataset.pinId);
    const rect = position(state, part, Number(spot.dataset.index));
    for (const key of axes) spot.style.setProperty("--" + key, rect[key] + "%");
  }
}

function spots(state, part, number, changed, tip) {
  const pressed = state.selected === part.id;
  const style = part.status === "empty" ? "data-empty" : tone(part.status);
  return [part.rect, ...(part.extraRects ?? [])].map((_, i) => {
    const { x, y, w, h } = position(state, part, i);
    return `<button type="button" class="sd-pinmap-spot" data-pin-id="${escape(part.id)}" data-index="${i}" data-sd-tip-for="${escape(tip)}"
      style="--x:${x}%;--y:${y}%;--w:${w}%;--h:${h}%" ${style} ${changed ? "data-changed" : ""}
      aria-pressed="${pressed}" aria-label="${number} ${escape(part.label)}${i ? ` · group ${i + 1}` : ""} · ${cap(part.status)}">
      <span class="sd-pinmap-pin">${number}</span> <span class="sd-pinmap-label">${escape(part.label)}</span>
      ${state.editing ? '<span class="sd-pinmap-handle" data-handle="se"></span>' : ""}
    </button>`;
  }).join("");
}

function mapImage(s, key, url, rear) {
  const label = rear ? "Rear I/O" : "Motherboard";
  if (!url) return `<img class="sd-pinmap-img" draggable="false" src="${schematic(rear ? s.rearPorts : s.slots, rear)}" alt="${label} schematic">`;
  const { crop, width, height } = s.photos[key];
  if (!crop) return `<img class="sd-pinmap-img" draggable="false" src="${escape(url)}" alt="${label}">`;
  const { x, y, w, h } = crop;
  return `<svg class="sd-pinmap-img" role="img" aria-label="${label}"
    viewBox="${x * width / 100} ${y * height / 100} ${w * width / 100} ${h * height / 100}">
    <image width="${width}" height="${height}" href="${escape(url)}"/></svg>`;
}

export function inspector(s, state, rear) {
  const part = (rear ? s.rearPorts : s.slots).find(p => p.id === state.selected);
  if (!part) return '<p class="sd-empty">No slots in this category</p>';
  return rear ? portCard(s, part) : slotCard(s, part);
}

export function mapShell(rear) {
  const devices = rear ? '<div class="sd-regions" id="connections"></div>' : "";
  const id = rear ? "rear-io-map" : "board-map";
  const zoom = (command, label, tip) => `<button type="button" class="sd-btn sd-btn-sm" data-sd-pinmap-zoom-${command}
    aria-controls="${id}" data-sd-tip="${tip}" ${command === "reset" ? "disabled" : ""}>${label}</button>`;
  return `${rear ? "" : '<div id="summary"></div>'}
    <section class="sd-region">
      <div class="sd-stack" id="map-toolbar" style="--gap:12px"></div>
      <div class="sd-pinmap-layout">
        <div class="sd-regions">
          <div class="sd-region">
            <div class="sd-cluster">
              ${zoom("out", "Zoom out", "Zoom out (−)")}
              ${zoom("reset", "Reset", "Reset zoom and pan (0)")}
              ${zoom("in", "Zoom in", "Zoom in (+)")}
              <output class="sd-num" aria-label="Zoom" aria-live="off">100%</output>
            </div>
            ${compactMap.matches ? `<div class="sd-schedule-board" role="region" tabindex="0" aria-label="Pin positions">
              <div class="sd-schedule-canvas" style="--min-w:${rear ? 900 : 720}px">` : ""}
            <figure class="sd-pinmap" data-sd-pinmap="manual" data-sd-pinmap-zoom id="${id}" aria-label="${rear ? "Rear I/O" : "Board"} map">
              <div class="sd-pinmap-stage" style="--pinmap-max-h:none">
                <div class="sd-pinmap-canvas">
                  <div class="sd-pinmap-img" id="map-image"></div>
                  <div class="sd-pinmap-layer"></div>
                </div>
              </div>
            </figure>
            ${compactMap.matches ? "</div></div>" : ""}
            <div class="sd-cluster" id="shortcuts" role="group" aria-label="${rear ? "Rear I/O" : "Board"} shortcuts"></div>
          </div>
          ${compactMap.matches ? "" : devices}
        </div>
        <aside class="sd-pinmap-aside sd-stack" id="inspector" aria-live="polite" aria-label="Selected slot details"></aside>
      </div>
    </section>
    ${compactMap.matches ? devices : ""}`;
}

export function pinmap(root, s, maps, rear, changed, update) {
  const page = rear ? "rear-io" : "board";
  const state = maps[page];
  const key = rear ? s.board.rearIoPhotoKey : s.board.photoKey;
  const url = assetUrl(s, key);
  const all = rear ? s.rearPorts : s.slots;
  const parts = all.filter(p => !state.filter || category(p) === state.filter);
  if (!parts.some(p => p.id === state.selected)) {
    state.selected = parts.find(p => p.status === (rear ? "populated" : "shared_lanes"))?.id ?? parts[0]?.id;
  }
  const source = { custom: "Calibrated", verified: "Verified", heuristic: "Auto-layout" }[s.layoutMeta.source];
  const label = rear ? "Rear I/O" : "Board";
  const history = state.editing || state.undoStack.length || state.redoStack.length;
  const showLayout = history || maps.board.edits.size || maps["rear-io"].edits.size || s.layoutMeta.calibrated;
  const chips = parts.map(p => `<button type="button" class="sd-chip" data-action="select" data-key="${escape(p.id)}"
    aria-pressed="${p.id === state.selected}"><span class="sd-chip-key">${all.indexOf(p) + 1}</span>${escape(p.label)}</button>`);
  update("#map-toolbar", `<div class="sd-split">
      <div class="sd-region-head"><h2 class="sd-title">${label} map</h2>
        <span class="sd-badge">${source}</span>
        ${!url ? '<span class="sd-badge">Schematic</span>' : ""}
      </div>
      ${rear ? "" : `<div class="sd-seg sd-seg-wrap" role="group" aria-label="Slot category">
        ${filters.map((name, i) => `<button type="button" data-action="filter" data-key="${i}" aria-pressed="${state.filter === i}">${escape(name)}</button>`).join("")}
      </div>`}
    </div>
    <div class="sd-split">
      <div class="sd-cluster">
        ${action(rear ? "Calibrate rear pins" : "Calibrate pins", "calibrate", "", `aria-pressed="${state.editing}" data-sd-tip="Move or resize pins on this map"`)}
        ${history ? action("Undo", "undo", "", 'data-sd-tip="Undo pin change (Ctrl+Z)"') + action("Redo", "redo", "", 'data-sd-tip="Redo pin change (Ctrl+Y)"') : ""}
        ${showLayout ? action("Save layout", "save", "", 'data-sd-tip="Save positions on both maps"') + action("Reset layout", "reset", "", 'data-sd-tip="Restore default positions on both maps"') : ""}
        ${action("Rescan", "rescan", "", 'data-sd-tip="Check for hardware changes"')}
      </div>
      ${photoTools(s, key, rear ? `${s.board.product} rear I/O` : s.board.product)}
    </div>
    ${state.editing ? '<p class="sd-muted">Drag pins or use arrow keys to move. Drag a corner or use Alt + arrows to resize. Saving applies to both maps.</p>' : ""}`);
  const figure = root.querySelector(".sd-pinmap");
  figure.toggleAttribute("data-calibrating", state.editing);
  update("#map-image", mapImage(s, key, url, rear));
  const tipId = part => `tip-${page}-${part.id}`;
  update(".sd-pinmap-layer", parts.map(p => spots(state, p, all.indexOf(p) + 1, changed.has(p.id), tipId(p))).join(""));
  update("#shortcuts", chips.join("") + parts.map(p => pinTip(s, p, tipId(p))).join(""));
  update("#inspector", inspector(s, state, rear));
  if (rear) update("#connections", connections(s));
}
