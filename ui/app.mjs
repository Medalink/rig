import { init, fps } from "./signal/signal.js";
import { fetchRelease } from "./packages/app-releases/index.mjs";
import { desktopUpdate } from "./desktop.mjs";

import { startRig } from "./rig.mjs";
import { watchFrames, navigate } from "./navigation.mjs";
init();
watchFrames(fps);
startRig(navigate);

const element = id => document.getElementById(id);
const status = element("status");
const check = element("check");
const barCheck = element("bar-check");
const updateGlyph = element("bar-update-glyph");
const apply = element("apply");
const offer = element("offer");
const installed = element("version").textContent;
const desktop = Boolean(window.__TAURI__);
let current;
let update;

element("bar-version")?.replaceChildren(installed);
element("bar-surface")?.replaceChildren(desktop ? "desktop" : "web");

function setStatus(message, tone, alert = false) {
  status.textContent = message;
  element("bar-status")?.replaceChildren(tone === "danger" ? "Update failed" : message);
  updateGlyph?.setAttribute("data-tone", tone);
  updateGlyph?.toggleAttribute("data-alert", alert || tone === "danger");
}

function notes(releases) {
  const groups = releases.map(release => {
    const group = document.createElement("article");
    group.className = "sd-update-group";
    const title = document.createElement("h3");
    title.className = "sd-region-title";
    title.textContent = release.version;
    const list = document.createElement("ul");
    list.className = "sd-update-list";
    for (const text of release.notes) {
      const item = document.createElement("li");
      item.textContent = text;
      list.append(item);
    }
    group.append(title, list);
    return group;
  });
  element("history").replaceChildren(...groups);
}

async function run(button, work) {
  if (check.disabled || apply.disabled) return;
  check.disabled = apply.disabled = true;
  if (barCheck) barCheck.disabled = true;
  button.setAttribute("aria-busy", "true");
  try {
    await work();
  } catch (error) {
    setStatus(error.message || String(error), "danger");
  } finally {
    button.removeAttribute("aria-busy");
    check.disabled = apply.disabled = false;
    if (barCheck) barCheck.disabled = false;
  }
}

async function refresh(manual) {
  offer.hidden = true;
  setStatus(manual ? "Checking for updates…" : "Loading release notes…", "pending");
  current ??= await fetchRelease("rig");
  const history = [current, ...current.history];
  notes(history);
  if (!manual && (desktop || installed === current.version)) {
    setStatus(installed === "0.0.0-dev" ? "Development build" : `Running ${installed}`, "success");
    return;
  }
  update = desktop ? await desktopUpdate() : null;
  if (!update) {
    setStatus("You’re up to date.", "success");
    return;
  }
  setStatus(`Running ${installed}`, "pending", true);
  element("available").textContent = `${update.version} available`;
  apply.textContent = desktop ? "Install and restart" : "Reload";
  notes([update, ...(update.history ?? history).filter(item => item.version !== update.version && item.version !== "0.0.0-dev")]);
  offer.hidden = false;
}

const checkForUpdates = event => run(event.currentTarget, () => refresh(true));
check.addEventListener("click", checkForUpdates);
barCheck?.addEventListener("click", checkForUpdates);
apply.addEventListener("click", () => run(apply, async () => {
  if (!update || offer.hidden) return;
  setStatus(desktop ? "Installing…" : "Reloading…", "pending");
  await update.apply();
}));
run(check, () => refresh(false));
