import { assetUrl } from "./rig-ipc.mjs";
import { schematic } from "./schematic.mjs";
import { action, escape, isStorage, photoTools, portCard, slotCard, tone } from "./hardware.mjs";

export const compactMap = matchMedia("(max-width: 767px), (pointer: coarse)");
const filters = ["All", "Storage & M.2", "Core & PCIe", "Headers"];
const category = part => isStorage(part) ? 1 : ["cpu", "ram", "pcie"].includes(part.kind) ? 2 : 3;

export function pinState() {
  return { selected: null, filter: 0, editing: false, edits: new Map() };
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

export function changePin(state, { id, spot, x, y, w, h }) {
  if (!state.edits.has(id)) state.edits.set(id, []);
  state.edits.get(id)[Number(spot.dataset.index)] = { x, y, w: Math.min(w, 100 - x), h: Math.min(h, 100 - y) };
}

function spots(state, part, number, changed) {
  const pressed = state.selected === part.id;
  const style = part.status === "empty" ? "data-empty" : tone(part.status);
  return [part.rect, ...(part.extraRects ?? [])].map((_, i) => {
    const { x, y, w, h } = position(state, part, i);
    return `<button type="button" class="sd-pinmap-spot" data-pin-id="${escape(part.id)}" data-index="${i}"
      style="--x:${x}%;--y:${y}%;--w:${w}%;--h:${h}%" ${style} ${changed ? "data-changed" : ""}
      aria-pressed="${pressed}" aria-label="${number} ${escape(part.label)}${i ? ` · group ${i + 1}` : ""}">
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

export function pinmap(s, maps, rear, changed) {
  const state = rear ? maps["rear-io"] : maps.board;
  const key = rear ? s.board.rearIoPhotoKey : s.board.photoKey;
  const url = assetUrl(s, key);
  const all = rear ? s.rearPorts : s.slots;
  const parts = all.filter(p => !state.filter || category(p) === state.filter);
  if (!parts.some(p => p.id === state.selected)) {
    state.selected = parts.find(p => p.status === (rear ? "populated" : "shared_lanes"))?.id ?? parts[0]?.id;
  }
  const source = { custom: "Calibrated", verified: "Verified", heuristic: "Auto-layout" }[s.layoutMeta.source];
  const label = rear ? "Rear I/O" : "Board";
  const dirty = maps.board.edits.size || maps["rear-io"].edits.size;
  const chips = parts.map(p => `<button type="button" class="sd-chip" data-action="select" data-key="${escape(p.id)}"
    aria-pressed="${p.id === state.selected}"><span class="sd-chip-key">${all.indexOf(p) + 1}</span>${escape(p.label)}</button>`);
  return `<section class="sd-region">
    <div class="sd-stack" style="--gap:12px">
      <div class="sd-split">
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
          ${action(rear ? "Calibrate rear pins" : "Calibrate pins", "calibrate", "", `aria-pressed="${state.editing}"`)}
          ${state.editing || dirty || s.layoutMeta.calibrated ? action("Save layout", "save") + action("Reset layout", "reset") : ""}
          ${action("Rescan", "rescan")}
        </div>
        ${photoTools(s, key, rear ? "rear I/O" : "board")}
      </div>
      ${state.editing ? '<p class="sd-muted">Drag pins or use arrow keys to move. Drag a corner or use Alt + arrows to resize. Saving applies to both maps.</p>' : ""}
    </div>
    <div class="sd-grid" style="--min:max(21rem,45%)">
      <div class="sd-region">
        <div class="sd-schedule-board" role="region" tabindex="0" aria-label="${label} pin positions">
          <div class="sd-schedule-canvas" style="--min-w:${compactMap.matches ? (rear ? 760 : 640) : 0}px">
            <figure class="sd-pinmap" data-sd-pinmap="manual" ${state.editing ? "data-calibrating" : ""} aria-label="${label} map">
              ${mapImage(s, key, url, rear)}
              <div class="sd-pinmap-layer">${parts.map(p => spots(state, p, all.indexOf(p) + 1, changed.has(p.id))).join("")}</div>
            </figure>
          </div>
        </div>
        <div class="sd-cluster" role="group" aria-label="${label} shortcuts">${chips.join("")}</div>
      </div>
      <div class="sd-stack" id="inspector" aria-live="polite">${inspector(s, state, rear)}</div>
    </div>
  </section>`;
}
