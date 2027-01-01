// Zoom the PDF within the work area. The controls retain their touch sizes.
"use strict";

let gesture;
const between = (n, low, high) => Math.min(high, Math.max(low, n));

function scaleAt(value, x, y) {
  const before = picture.getBoundingClientRect();
  if (!before.width || !before.height) return;
  const across = (x - before.left) / before.width;
  const down = (y - before.top) / before.height;
  zoom = between(Math.round(value), 5, 500) + "%";
  one("#zoom").textContent = zoom;
  one('#steps [data-open="Zoom"]').setAttribute("aria-label", "Zoom, " + zoom);
  fitPage();
  const after = picture.getBoundingClientRect();
  paper.scrollBy(after.left + after.width * across - x,
    after.top + after.height * down - y);
}

function stepZoom(factor) {
  if (!geometry) return;
  const rect = paper.getBoundingClientRect();
  const value = 100 * picture.width / geometry.width * factor;
  scaleAt(value, rect.x + rect.width / 2, rect.y + rect.height / 2);
}

function fingers(touches) {
  const [a, b] = touches;
  return {
    x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2,
    gap: Math.hypot(b.clientX - a.clientX, b.clientY - a.clientY),
  };
}

paper.addEventListener("touchstart", event => {
  if (busy || !geometry || event.touches.length !== 2) return;
  event.preventDefault();
  const { gap } = fingers(event.touches);
  gesture = 100 * picture.width / geometry.width / Math.max(1, gap);
}, { passive: false });

paper.addEventListener("touchmove", event => {
  if (!gesture || event.touches.length !== 2) return;
  event.preventDefault();
  const { gap, x, y } = fingers(event.touches);
  scaleAt(gesture * gap, x, y);
}, { passive: false });

function endZoom() {
  if (gesture) scheduleDetail();
  gesture = null;
}

paper.addEventListener("touchend", endZoom);
paper.addEventListener("touchcancel", endZoom);
window.addEventListener("blur", endZoom);
