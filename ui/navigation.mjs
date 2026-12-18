const links = document.querySelectorAll(".sd-rail-item");
const content = document.querySelector(".sd-shell-content");

function navigate() {
  const releases = location.hash === "#releases";
  const section = releases ? "Releases" : "Settings";
  document.getElementById("section-label").textContent = section;
  document.getElementById("bar-section")?.replaceChildren(section);
  for (const link of links) {
    if (link.hash === (releases ? "#releases" : "#settings")) link.setAttribute("aria-current", "page");
    else link.removeAttribute("aria-current");
  }
  document.querySelector('[aria-labelledby="appearance"]').hidden = releases;
  document.querySelector('[aria-labelledby="updates"]').hidden = releases;
  document.querySelector('[aria-labelledby="notes"]').hidden = !releases;
  content.scrollTop = 0;
}

window.addEventListener("hashchange", () => {
  navigate();
  document.getElementById("main").focus();
});
navigate();

export function watchFrames(fps) {
  const spark = document.getElementById("bar-spark");
  const bars = document.getElementById("bar-bars");
  const shares = document.getElementById("bar-shares");
  const reading = document.getElementById("bar-fps");
  const used = document.getElementById("bar-share-used");
  const headroom = document.getElementById("bar-share-headroom");
  const idle = document.getElementById("bar-share-idle");
  const label = document.getElementById("bar-share-label");
  if (!spark || !bars || !shares || !reading || !used || !headroom || !idle || !label) return;

  const samples = [];
  const percent = value => Math.min(100, Math.round(value / 60 * 100));
  fps.subscribe(value => {
    samples.push(value);
    if (samples.length > 12) samples.shift();
    spark.dataset.values = samples.length === 1 ? `${value} ${value}` : samples.join(" ");
    reading.textContent = `${value} fps`;
    for (const [index, bar] of Array.from(bars.children).entries()) {
      const sample = samples.at(index - bars.childElementCount);
      bar.style.setProperty("--v", percent(sample ?? 0));
      if (sample < 20) bar.dataset.tone = "danger";
      else if (sample < 58) bar.dataset.tone = "warning";
      else delete bar.dataset.tone;
    }

    const pct = percent(value);
    const idlePct = value === 0 ? 100 : 0;
    used.style.setProperty("--v", `${100 - pct - idlePct}%`);
    headroom.style.setProperty("--v", `${pct}%`);
    idle.style.setProperty("--v", `${idlePct}%`);
    label.textContent = `${pct}% of 60 fps`;
    shares.setAttribute("aria-label", `${value} fps, ${pct}% of the 60 fps target`);
  });
}
