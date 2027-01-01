// The base image stays visible while the visible region is redrawn. Never
// cache speculative full pages or a tile from another document revision.
"use strict";

const nearby = new Map();
let detailSequence = 0;
let detailTimer;
let pressure = false;

function clearDetail() {
  detailSequence++;
  clearTimeout(detailTimer);
  one("#detail")?.remove();
}

window.bearMemoryPressure = () => {
  pressure = true;
  nearby.clear();
  clearDetail();
  previousThumbs = "";
  one("#thumbs").querySelectorAll("img").forEach(img => img.remove());
};

function pageFromCache(next, navigating) {
  clearDetail();
  if (!navigating || !doc || !geometry || pressure) {
    nearby.clear();
    return;
  }
  const hit = nearby.get(next);
  nearby.delete(next);
  if (!geometry.confirmDisplay && Math.abs(doc.page - next) === 1) {
    nearby.set(doc.page, geometry);
  }
  let bytes = 0;
  for (const [page, item] of nearby) {
    // Allow for decoded RGBA and UTF-16 storage of a base64 string.
    const cost = 4 * item.pixelWidth * item.pixelHeight + 2 * item.image.length;
    if (Math.abs(page - next) > 1 || !(cost + bytes <= 12 * 1024 * 1024)) {
      nearby.delete(page);
    } else {
      bytes += cost;
    }
  }
  return hit;
}

function visibleArea() {
  const frame = paper.getBoundingClientRect();
  const page = sheet.getBoundingClientRect();
  const x = Math.max(0, frame.left - page.left);
  const y = Math.max(0, frame.top - page.top);
  const w = Math.min(frame.right, page.right) - page.left - x;
  const h = Math.min(frame.bottom, page.bottom) - page.top - y;
  if (w <= 0 || h <= 0) return;
  const region = {
    x: x / page.width, y: y / page.height,
    w: w / page.width, h: h / page.height,
  };
  const ratio = Math.min(window.devicePixelRatio || 1, 2048 / w, 2048 / h,
    Math.sqrt(2000000 / (w * h)), 16384 / Math.max(page.width, page.height));
  if (page.width * ratio <= geometry.pixelWidth * 1.05) return;
  return { region, width: Math.ceil(w * ratio), page: doc.page };
}

function scheduleDetail() {
  const sequence = ++detailSequence;
  clearTimeout(detailTimer);
  if (!geometry || pressure || document.hidden) return;
  detailTimer = setTimeout(() => refine(sequence), 140);
}

async function refine(sequence) {
  const current = () => sequence === detailSequence && !pressure;
  if (!current() || !geometry || busy || gesture || dialog.open) return;
  const area = visibleArea();
  if (!area) return clearDetail();
  try {
    const result = await request("render", area, current);
    if (!current()) return;
    const tile = new Image();
    tile.src = result.image;
    tile.alt = "";
    tile.id = "detail";
    tile.draggable = false;
    await tile.decode();
    if (!current()) return;
    const { x, y, w, h } = area.region;
    Object.assign(tile.style, {
      left: x * 100 + "%", top: y * 100 + "%",
      width: w * 100 + "%", height: h * 100 + "%",
    });
    one("#detail")?.remove();
    sheet.append(tile);
  } catch {
    // A rejected detail request must leave the readable base page in place.
  }
}

paper.addEventListener("scroll", scheduleDetail, { passive: true });
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    nearby.clear();
    clearDetail();
  } else {
    scheduleDetail();
  }
});
