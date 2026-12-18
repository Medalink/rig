export function drawing(width, height, content) {
  const ink = getComputedStyle(document.body).color;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}" fill="none" stroke="${ink}" stroke-width="2">${content}</svg>`;
  return "data:image/svg+xml," + encodeURIComponent(svg);
}

function repeat(n, draw) {
  return Array.from({ length: n }, (_, i) => draw(i)).join("");
}

function socket({ x, y, w, h }, kind, height) {
  const width = w * 10;
  const depth = h * height / 100;
  const frame = `<rect width="${width}" height="${depth}" />`;
  let detail;
  if (kind === "ram") {
    detail = repeat(4, i => `<rect x="${(i + 0.2) * width / 4}" y="6" width="${width / 7}" height="${depth - 12}"/>`);
  } else if (kind === "cpu") {
    detail = `<rect x="12%" y="12%" width="76%" height="76%"/><path d="M20 20h24L20 44Z"/>`;
  } else if (["m2", "pcie", "dimm2"].includes(kind)) {
    detail = `<path d="M8 ${depth / 2}H${width - 8}"/><circle cx="16" cy="${depth / 2}" r="6"/>`;
  } else {
    detail = `<rect x="10%" y="16%" width="80%" height="68%"/>`;
  }
  return `<svg x="${x * 10}" y="${y * height / 100}" width="${width}" height="${depth}">${frame}${detail}</svg>`;
}

export function schematic(parts, rear) {
  const height = rear ? 305 : 1100;
  const traces = repeat(10, i => `<path d="M${315 + i * 6} 0v${490 - i * 6}l${56 + i * 6} 56h${240 - i * 6}l100 100v260"/>
    <path d="M0 ${610 + 12 * i}h70l40 40v260l110 110h${310 + i * 8}" transform="translate(${i * 5} 0)"/>`);
  const hardware = parts.map(part => [part.rect, ...(part.extraRects ?? [])]
    .map(rect => socket(rect, part.kind, height)).join("")).join("");
  return drawing(1000, height, `<g opacity=".26">
    <rect x="10" y="10" width="980" height="${height - 20}"/>
    ${[28, height - 28].map(y => [28, 972].map(x => `<circle cx="${x}" cy="${y}" r="9"/>`).join("")).join("")}
    ${rear ? "" : `<g opacity=".45">${traces}</g>
      ${repeat(14, i => `<rect x="${392 + 18 * i}" y="65" width="12" height="48"/>`)}
      ${repeat(13, i => `<path d="M750 ${685 + 16 * i}h90l26 26"/>`)}
      ${repeat(8, i => `<circle cx="${185 + i * 35}" cy="1040" r="10"/>`)}`}
    ${hardware}</g>`);
}
