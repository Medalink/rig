import { toast } from "./signal/signal.js";
import { connect, invoke, preview, upload } from "./rig-ipc.mjs";
import { action, connections, escape, live, storage, summary } from "./hardware.mjs";
import { changePin, compactMap, inspector, layout, pinmap, pinState } from "./maps.mjs";

const element = id => document.getElementById(id);
const root = element("hardware");
const maps = { board: pinState(), "rear-io": pinState() };
const changed = new Map();
const pending = new Set();
let snapshot;
let page;
let unread = 0;
let dragging = false;
let lastMarkup;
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
  for (const button of document.querySelectorAll("[data-action]")) {
    const waiting = pending.has(controlKey(button));
    button.disabled = waiting || (!snapshot && button.dataset.action !== "retry");
    if (waiting) button.setAttribute("aria-busy", "true");
    else button.removeAttribute("aria-busy");
  }
}

function render() {
  if (!snapshot || dragging) return;
  const s = snapshot;
  const photos = Object.values(s.photos);
  const cached = photos.filter(p => p.status === "cached").length;
  element("cache-status").textContent = `${cached} cached / ${photos.length} total`;
  element("machine").textContent = preview ? "Preview" : s.hostname;
  root.removeAttribute("aria-busy");
  let html = "";
  if (page === "board") html = summary(s) + pinmap(s, maps, false, changed);
  if (page === "rear-io") html = pinmap(s, maps, true, changed) + connections(s);
  if (page === "storage") html = storage(s);
  if (page === "live") html = live(s);
  if (html !== lastMarkup) {
    const mapScroll = root.querySelector(".sd-schedule-board")?.scrollLeft;
    const focused = document.activeElement;
    const key = root.contains(focused) ? controlKey(focused) : null;
    const buttons = () => Array.from(root.querySelectorAll("button")).filter(button => controlKey(button) === key);
    const index = key ? buttons().indexOf(focused) : -1;
    root.innerHTML = html;
    lastMarkup = html;
    const viewport = root.querySelector(".sd-schedule-board");
    if (viewport && mapScroll) viewport.scrollLeft = mapScroll;
    if (index >= 0) buttons()[index]?.focus({ preventScroll: true });
  }
  busy();
  if (reveal) {
    reveal = false;
    const target = root.querySelector('.sd-pinmap-spot[aria-pressed="true"]');
    target?.focus({ preventScroll: true });
    target?.closest(".sd-grid").scrollIntoView({ block: "start" });
    target?.scrollIntoView({ block: "nearest", inline: "center" });
  }
}

function receive(next) {
  if (snapshot && snapshot.layoutMeta.boardKey !== next.layoutMeta.boardKey) {
    maps.board = pinState();
    maps["rear-io"] = pinState();
  }
  snapshot = next;
  render();
}

function select(id) {
  const state = maps[page];
  state.selected = id;
  for (const node of root.querySelectorAll('[data-pin-id], [data-action="select"]')) {
    node.setAttribute("aria-pressed", String((node.dataset.pinId ?? node.dataset.key) === id));
  }
  if (compactMap.matches && !dragging) {
    root.querySelector('.sd-pinmap-spot[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "center" });
  }
  element("inspector").innerHTML = inspector(snapshot, state, page === "rear-io");
  lastMarkup = null;
  busy();
}

root.addEventListener("sd:pinmap-select", ({ detail }) => select(detail.id));
root.addEventListener("sd:pinmap-move", ({ detail }) => {
  if (maps[page].selected !== detail.id) select(detail.id);
});
root.addEventListener("sd:pinmap-change", ({ detail }) => {
  changePin(maps[page], detail);
  lastMarkup = null;
});
root.addEventListener("pointerdown", event => {
  if (event.target.closest("[data-calibrating] .sd-pinmap-spot")) dragging = true;
});
for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
  window.addEventListener(type, () => {
    if (!dragging) return;
    dragging = false;
    requestAnimationFrame(render);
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

function filePicker() {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "image/jpeg,image/png,image/webp";
  return new Promise(resolve => {
    input.onchange = () => resolve(input.files[0]);
    input.oncancel = () => resolve();
    input.click();
  });
}

async function perform(name, key) {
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
    case "upload": {
      const file = await filePicker();
      if (!file) return;
      await upload(key, file);
      toast("Photo uploaded");
      break;
    }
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
  const waits = ["rescan", "save", "lookup", "refetch", "upload", "clear", "reset"].includes(button.dataset.action);
  if (pending.has(id)) return;
  if (waits) pending.add(id);
  try {
    const task = perform(button.dataset.action, button.dataset.key);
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
    await connect(receive, hardwareChange);
  } catch (error) {
    root.removeAttribute("aria-busy");
    root.innerHTML = `<div class="sd-banner" data-tone="warning" role="alert">
      <b>Couldn’t read hardware</b>${escape(error.message || error)}${action("Retry", "retry")}</div>`;
  }
}

export function startRig(navigate) {
  compactMap.addEventListener("change", render);
  new MutationObserver(async () => {
    if (!snapshot) return;
    if (preview) receive(await invoke("get_snapshot"));
    else render();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  root.addEventListener("click", activate);
  element("cache-actions").addEventListener("click", activate);
  navigate(next => {
    page = next;
    if (page === "live") markUnread(0);
    render();
  });
  boot();
}
