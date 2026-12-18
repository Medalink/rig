import { escape, photoImage } from "./hardware.mjs";
import { invoke, upload } from "./rig-ipc.mjs";

export function mediaDialog(snapshot, key, part, receive) {
  const dialog = document.createElement("dialog");
  dialog.className = "sd-dialog";
  dialog.setAttribute("aria-labelledby", "media-title");
  dialog.innerHTML = `<header class="sd-dialog-head"><h2 id="media-title" class="sd-title">Set photo / link</h2></header>
    <div class="sd-dialog-body sd-stack">
      <h3 class="sd-region-title">${escape(part)}</h3>
      <div id="media-preview"></div>
      <form class="sd-field" id="photo-form">
        <label class="sd-field-label" for="photo-url">Paste image URL or product page URL</label>
        <div class="sd-input-group">
          <input type="url" id="photo-url" required placeholder="https://" autofocus>
          <button class="sd-btn sd-btn-primary">Use URL</button>
        </div>
      </form>
      <form class="sd-field" id="link-form">
        <label class="sd-field-label" for="product-url">Product page link</label>
        <div class="sd-input-group">
          <input type="url" id="product-url" required placeholder="https://">
          <button class="sd-btn">Save link</button>
        </div>
        <div class="sd-cluster"><button type="button" class="sd-btn sd-btn-ghost" id="clear-link">Clear link</button></div>
      </form>
      <div class="sd-cluster">
        <input type="file" id="local-image" accept="image/jpeg,image/png,image/webp" hidden>
        <button type="button" class="sd-btn" id="upload-image">Upload local image</button>
        <span>Paste image with <kbd>Ctrl+V</kbd></span>
      </div>
      <div id="media-status" class="sd-banner" role="status" hidden></div>
    </div>
    <footer class="sd-dialog-foot"><button type="button" class="sd-btn" id="media-done">Done</button></footer>`;
  const field = id => dialog.querySelector("#" + id);
  const status = field("media-status");
  const product = field("product-url");
  const picker = field("local-image");
  const clear = field("clear-link");
  const controls = dialog.querySelectorAll(".sd-dialog-body :is(button, input)");

  function refresh(s) {
    product.defaultValue = s.photos[key]?.productUrl ?? "";
    product.value = product.defaultValue;
    clear.hidden = !product.value;
    field("media-preview").innerHTML = photoImage(s, key, part);
  }

  function message(text, tone) {
    status.hidden = false;
    status.dataset.tone = tone;
    status.textContent = text;
  }

  async function save(work, success) {
    if (dialog.hasAttribute("aria-busy")) return;
    const focused = document.activeElement;
    dialog.setAttribute("aria-busy", "true");
    for (const control of controls) control.disabled = true;
    message("Saving…", "pending");
    try {
      let failure;
      try {
        await work();
      } catch (error) {
        failure = error.message || String(error);
      }
      const next = await invoke("get_snapshot");
      receive(next);
      if (!failure || failure.startsWith("Product link saved")) refresh(next);
      if (failure) message(failure, failure.startsWith("Product link saved") ? "warning" : "danger");
      else message(success, "success");
    } catch (error) {
      message(error.message || String(error), "danger");
    } finally {
      dialog.removeAttribute("aria-busy");
      for (const control of controls) control.disabled = false;
      if (dialog.open && document.activeElement === document.body) {
        (focused.hidden ? product : focused).focus({ preventScroll: true });
      }
    }
  }

  field("photo-form").onsubmit = event => {
    event.preventDefault();
    save(() => invoke("set_photo_from_url", { key, url: field("photo-url").value.trim() }), "Photo saved");
  };
  field("link-form").onsubmit = event => {
    event.preventDefault();
    save(() => invoke("set_product_link", { key, url: product.value.trim() }), "Product link saved");
  };
  clear.onclick = () => save(() => invoke("set_product_link", { key, url: null }), "Product link cleared");
  function send(file) {
    const link = product.value.trim();
    const edited = link && link !== product.defaultValue;
    return save(() => upload(key, file, edited ? link : null), "Photo uploaded");
  }
  field("upload-image").onclick = () => {
    message("Choose a JPEG, PNG or WebP image up to 12 MiB.", "pending");
    picker.click();
  };
  picker.oncancel = () => { status.hidden = true; };
  picker.onchange = () => {
    if (picker.files[0]) send(picker.files[0]);
    picker.value = "";
  };
  dialog.onpaste = event => {
    const image = Array.from(event.clipboardData.files).find(file => file.type.startsWith("image/"));
    if (!image) return;
    event.preventDefault();
    send(image);
  };
  field("media-done").onclick = () => dialog.close();
  dialog.onclose = () => {
    dialog.remove();
    const buttons = document.querySelectorAll('[data-action="media"]');
    Array.from(buttons).find(b => b.dataset.key === key && b.dataset.part === part)?.focus({ preventScroll: true });
  };
  refresh(snapshot);
  document.body.append(dialog);
  dialog.showModal();
}
