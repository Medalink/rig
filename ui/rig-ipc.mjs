const tauri = window.__TAURI__;
export const preview = !tauri;
let sample;
let subscriptions = [];

export async function connect(receive, change, telemetry) {
  for (const stop of subscriptions) stop();
  subscriptions = [];
  if (preview) {
    const { previewRig } = await import("./preview.mjs");
    sample = previewRig(change);
    const timer = setInterval(async () => telemetry(await invoke("get_telemetry")), 2000);
    subscriptions.push(() => clearInterval(timer));
  } else {
    subscriptions.push(await tauri.event.listen("rig:change", event => change(event.payload)));
    subscriptions.push(await tauri.event.listen("rig:telemetry", event => telemetry(event.payload)));
    subscriptions.push(await tauri.event.listen("rig:snapshot", event => receive(event.payload)));
  }
  const snapshot = await invoke("get_snapshot");
  receive(snapshot);
  telemetry(snapshot.telemetry);
}

export function invoke(command, args = {}) {
  return preview ? sample(command, args) : tauri.core.invoke(command, args);
}

export async function upload(key, file, productUrl) {
  if (file.size > 12 * 1024 * 1024) throw new Error("Choose a photo up to 12 MiB.");
  const buffer = await file.arrayBuffer();
  await invoke("set_custom_photo", { key, productUrl, bytes: Array.from(new Uint8Array(buffer)) });
}

export function assetUrl(snapshot, key) {
  const asset = snapshot.photos[key];
  if (preview) return asset?.url;
  if (!asset?.url?.startsWith("rig-photo:")) return;
  return tauri.core.convertFileSrc(asset.url.split("/").pop(), "rig-photo");
}
