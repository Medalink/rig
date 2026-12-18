import { toast } from "./signal/signal.js";
import { cooling, updateCooling, updateHeaders } from "./cooling.mjs";
import { systems, updateSystems } from "./systems.mjs";
import { mediaDialog } from "./media-dialog.mjs";
import { statusBar } from "./navigation.mjs";
import { connect, invoke, preview } from "./rig-ipc.mjs";
import { action, escape, live, storage, summary } from "./hardware.mjs";
import { changePin, compactMap, inspector, layout, mapShell, pinmap, pinState, restorePins } from "./maps.mjs";

const element = id => document.getElementById(id);
const root = element("hardware");
const maps = { board: pinState(), "rear-io": pinState() };
const views = { cooling, systems, storage, live };
const changed = new Map();
const pending = new Set();
const markup = new WeakMap();
let snapshot;
let page;
let unread = 0;
let dragging = false;
let deferredSnapshot;
let renderedPage;
let reveal = false;

function markUnread(count) {
  unread = count;
  element("unread").hidden = count === 0;
  element("unread").textContent = count || "";
}

function hardwareChange(event) {
  if (page !== "live") markUnread(unread + 1);
  const { kind, slotId } = event;
  toast(`${kind.charAt(0).toUpperCase() + kind.slice(1)} · ${event.summary}`, {
    tone: { added: "success", removed: "danger", updated: "pending" }[kind],
  });
  if (!slotId) return;
  clearTimeout(changed.get(slotId));
  changed.set(slotId, setTimeout(() => {
    changed.delete(slotId);
    for (const spot of root.querySelectorAll("[data-changed]")) {
      if (spot.dataset.pinId === slotId) spot.removeAttribute("data-changed");
    }
  }, 4500));
}

function controlKey(node) {
  return node.dataset.pinId ? `pin:${node.dataset.pinId}:${node.dataset.index}` : `${node.dataset.action}:${node.dataset.key ?? ""}`;
}

function busy() {
  const state = maps[page];
  const dirty = maps.board.edits.size || maps["rear-io"].edits.size;
  for (const button of document.querySelectorAll("[data-action]")) {
    const waiting = pending.has(controlKey(button));
    const action = button.dataset.action;
    button.disabled = waiting || (!snapshot && action !== "retry")
      || (action === "undo" && !state.undoStack.length)
      || (action === "redo" && !state.redoStack.length)
      || (action === "save" && !dirty);
    if (waiting) button.setAttribute("aria-busy", "true");
    else button.removeAttribute("aria-busy");
  }
}

function update(selector, html) {
  const node = selector ? root.querySelector(selector) : root;
  if (markup.get(node) === html) return;
  const focused = document.activeElement;
  const key = node.contains(focused) ? controlKey(focused) : null;
  const buttons = () => Array.from(node.querySelectorAll("button")).filter(button => controlKey(button) === key);
  const index = key ? buttons().indexOf(focused) : -1;
  node.innerHTML = html;
  markup.set(node, html);
  if (index >= 0) buttons()[index]?.focus({ preventScroll: true });
}

function updateReadings() {
  statusBar(snapshot);
  updateHeaders(root, snapshot);
  if (renderedPage === "cooling") updateCooling(root, snapshot);
  if (renderedPage === "systems") updateSystems(root, snapshot);
}

function telemetry(reading) {
  if (!snapshot || reading.timestampMs <= snapshot.telemetry.timestampMs) return;
  snapshot.telemetry = reading;
  updateReadings();
}

function render() {
  if (!snapshot || dragging) return;
  const s = snapshot;
  const photos = Object.values(s.photos);
  const cached = photos.filter(p => p.status === "cached").length;
  element("cache-status").textContent = `${cached} cached / ${photos.length} total`;
  element("machine").textContent = preview ? "Preview" : s.hostname;
  root.removeAttribute("aria-busy");
  if (maps[page]) {
    const rear = page === "rear-io";
    if (page !== renderedPage) update(null, mapShell(rear));
    if (!rear) update("#summary", summary(s));
    pinmap(root, s, maps, rear, changed, update);
  } else {
    update(null, views[page]?.(s) ?? "");
  }
  renderedPage = page;
  updateReadings();
  busy();
  if (reveal) {
    reveal = false;
    const target = root.querySelector('.sd-pinmap-spot[aria-pressed="true"]');
    target?.focus({ preventScroll: true });
    target?.closest(".sd-pinmap-layout").scrollIntoView({ block: "start" });
    target?.scrollIntoView({ block: "nearest", inline: "center" });
  }
}

function receive(next) {
  if (dragging) {
    deferredSnapshot = next;
    return;
  }
  if (snapshot && snapshot.layoutMeta.boardKey !== next.layoutMeta.boardKey) {
    markup.delete(root);
    renderedPage = null;
    maps.board = pinState();
    maps["rear-io"] = pinState();
  }
  if (snapshot && snapshot.telemetry.timestampMs > next.telemetry.timestampMs) next.telemetry = snapshot.telemetry;
  snapshot = next;
  render();
}

function select(id) {
  const state = maps[page];
  state.selected = id;
  for (const node of root.querySelectorAll('[data-pin-id], [data-action="select"]')) {
    node.setAttribute("aria-pressed", String((node.dataset.pinId ?? node.dataset.key) === id));
  }
  markup.delete(root.querySelector(".sd-pinmap-layer"));
  markup.delete(element("shortcuts"));
  update("#inspector", inspector(snapshot, state, page === "rear-io"));
  updateHeaders(root, snapshot);
  element("inspector").scrollTop = 0;
  busy();
}

const currentParts = () => page === "board" ? snapshot.slots : snapshot.rearPorts;

function historyAction(action) {
  if (dragging) return;
  restorePins(root, maps[page], currentParts(), action);
  markup.delete(root.querySelector(".sd-pinmap-layer"));
  busy();
}

window.addEventListener("keydown", event => {
  if (!maps[page]?.editing || !(event.ctrlKey || event.metaKey) || event.altKey || event.defaultPrevented) return;
  if (event.target.closest?.("input, textarea, select, [contenteditable], dialog")) return;
  const key = event.key.toLowerCase();
  if (key !== "z" && key !== "y") return;
  event.preventDefault();
  historyAction(key === "y" || event.shiftKey ? "redo" : "undo");
});

root.addEventListener("sd:pinmap-zoom", ({ detail }) => {
  const { scale, tx, ty, min, max } = detail;
  root.querySelector('output[aria-label="Zoom"]').value = Math.round(scale * 100) + "%";
  root.querySelector("[data-sd-pinmap-zoom-reset]").disabled = scale === 1 && !tx && !ty;
  root.querySelector("[data-sd-pinmap-zoom-in]").disabled = scale >= max;
  root.querySelector("[data-sd-pinmap-zoom-out]").disabled = scale <= min;
});
root.addEventListener("sd:pinmap-select", ({ detail }) => select(detail.id));
root.addEventListener("sd:pinmap-move", ({ detail }) => {
  if (maps[page].selected !== detail.id) select(detail.id);
});
root.addEventListener("sd:pinmap-change", ({ detail }) => {
  changePin(maps[page], currentParts().find(p => p.id === detail.id), detail);
  markup.delete(root.querySelector(".sd-pinmap-layer"));
  busy();
});
root.addEventListener("pointerdown", event => {
  if (event.target.closest("[data-calibrating] .sd-pinmap-spot")) dragging = true;
});
for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
  window.addEventListener(type, () => {
    if (!dragging) return;
    dragging = false;
    if (deferredSnapshot) {
      receive(deferredSnapshot);
      deferredSnapshot = null;
    } else if (renderedPage !== page) render();
  });
}

function confirmAction(label, detail) {
  const dialog = document.createElement("dialog");
  dialog.className = "sd-dialog";
  dialog.setAttribute("aria-labelledby", "confirm-title");
  dialog.innerHTML = `<form method="dialog" class="sd-dialog-body sd-stack">
    <h2 class="sd-title" id="confirm-title">${label}?</h2>
    <p class="sd-muted">${detail}</p>
    <div class="sd-cluster"><button class="sd-btn" value="cancel" autofocus>Cancel</button>
      <button class="sd-btn" data-tone="danger" value="confirm">${label}</button></div></form>`;
  document.body.append(dialog);
  return new Promise(resolve => {
    dialog.onclose = () => {
      resolve(dialog.returnValue === "confirm");
      dialog.remove();
    };
    dialog.showModal();
  });
}

async function perform(name, key, part) {
  const state = maps[page];
  switch (name) {
    case "retry": return boot();
    case "show":
      maps.board.selected = key;
      maps.board.filter = 0;
      reveal = true;
      if (location.hash !== "#board") location.hash = "board";
      else render();
      return;
    case "select": return select(key);
    case "undo":
    case "redo": return historyAction(name);
    case "filter":
      state.filter = Number(key);
      return render();
    case "calibrate":
      state.editing = !state.editing;
      return render();
    case "save":
    case "reset": {
      if (name === "reset" && !await confirmAction("Reset layout", "This removes saved and unsaved pin positions on both maps.")) return;
      const next = name === "save" ? await invoke("save_board_layout", { layout: layout(snapshot, maps) }) : await invoke("reset_board_layout");
      for (const map of Object.values(maps)) {
        map.edits.clear();
        map.undoStack.length = 0;
        map.redoStack.length = 0;
        map.editing = false;
      }
      receive(next);
      toast(name === "save" ? "Layout saved" : "Layout reset");
      return;
    }
    case "rescan":
      receive(await invoke("rescan_hardware"));
      toast("Hardware scan complete");
      return;
    case "lookup":
      await invoke("lookup_photos", { keys: null });
      toast("Checked for missing photos");
      break;
    case "refetch": {
      if (snapshot.photos[key].manual && !await confirmAction("Refetch photo", "A new photo will replace your upload.")) return;
      const result = await invoke("refresh_part_photo", { key });
      toast(result.status === "cached" ? "Photo refreshed" : "No photo found. You can upload one.");
      break;
    }
    case "media": return mediaDialog(snapshot, key, part, receive);
    case "open-link": return invoke("open_product_link", { url: key });
    case "clear":
      if (!await confirmAction("Clear photo cache", "This deletes cached photos, including your uploads, from Rig.")) return;
      await invoke("clear_photo_cache");
      toast("Photo cache cleared");
      break;
  }
  receive(await invoke("get_snapshot"));
}

async function activate(event) {
  const button = event.target.closest("[data-action]");
  if (!button) return;
  const id = controlKey(button);
  const waits = ["rescan", "save", "lookup", "refetch", "clear", "reset"].includes(button.dataset.action);
  if (pending.has(id)) return;
  if (waits) pending.add(id);
  try {
    const task = perform(button.dataset.action, button.dataset.key, button.dataset.part);
    if (waits) busy();
    await task;
  } catch (error) {
    toast(error.message || String(error), { tone: "danger" });
  } finally {
    pending.delete(id);
    busy();
  }
}

async function boot() {
  busy();
  try {
    await connect(receive, hardwareChange, telemetry);
  } catch (error) {
    root.removeAttribute("aria-busy");
    root.innerHTML = `<div class="sd-banner" data-tone="warning" role="alert">
      <b>Couldn’t read hardware</b>${escape(error.message || error)}${action("Retry", "retry")}</div>`;
  }
}

export function startRig(navigate) {
  compactMap.addEventListener("change", () => {
    renderedPage = null;
    render();
  });
  new MutationObserver(async () => {
    if (!snapshot) return;
    if (preview) receive(await invoke("get_snapshot"));
    else render();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  root.addEventListener("click", activate);
  document.querySelector(".sd-statusbar-icons").addEventListener("click", activate);
  element("cache-actions").addEventListener("click", activate);
  navigate(next => {
    page = next;
    if (page === "live") markUnread(0);
    render();
  });
  boot();
}
