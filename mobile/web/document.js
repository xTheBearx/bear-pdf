// Only native pickers see file paths. Responses carry values and page images.
"use strict";

const paper = one("#paper");
const sheet = one("#sheet");
const picture = one("#picture");
let geometry;
let generation = 0;
let busy = false;
let nextId = 0;
let pending = new Map();
let notification;
let previousThumbs = "";

window.bearReceive = (id, response) => {
  const deliver = pending.get(id);
  pending.delete(id);
  if (deliver) deliver(response);
};

function request(op, fields = {}) {
  const host = window.BearAndroid || window.webkit?.messageHandlers.bear;
  if (!host) throw Error("Open Bear PDF in the installed app.");
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    pending.set(id, reply => {
      if (reply.ok) resolve(reply);
      else reject(reply.cancelled ? null : Error(reply.error));
    });
    host.postMessage(JSON.stringify({ ...fields, id, op }));
  });
}

function status(message, delay = 2000) {
  const output = one("output");
  clearTimeout(notification);
  output.hidden = !message;
  output.textContent = message;
  if (delay) notification = setTimeout(() => { output.hidden = true; }, delay);
}

// Block conflicting operations while a picker or an edit is in flight.
async function perform(action) {
  if (busy) return;
  busy = true;
  const timer = setTimeout(() => status("Working…", 0), 300);
  const error = one("#error");
  error.hidden = true;
  try {
    await action();
  } catch (reason) {
    if (!reason) return;
    if (!dialog.open) openSheet("Bear PDF");
    error.hidden = false;
    error.textContent = reason.message || "Could not complete this action.";
    position();
  } finally {
    busy = false;
    clearTimeout(timer);
    if (one("output").textContent === "Working…") status("");
  }
}

async function begin() {
  const state = await request("start");
  if (state.pages) return display(state, true);
  start(state.draft);
}

function start(draft = false) {
  generation++;
  doc = null;
  geometry = null;
  delete root.dataset.layout;
  picture.removeAttribute("src");
  one("#thumbs").replaceChildren();
  one(".name").replaceChildren();
  one("#window").hidden = true;
  one("#start").hidden = false;
  one('[data-action="Open PDF"]').hidden = draft;
  one('[data-action="Recover"]').hidden = !draft;
  one('[data-action="Discard draft"]').hidden = !draft;
}

function updateHeader() {
  const title = one(".name");
  title.title = doc.name;
  const stem = document.createElement("span");
  stem.textContent = (doc.dirty ? "* " : "") + doc.name.replace(/\.pdf$/i, "");
  title.replaceChildren(stem, ".pdf");
  one("#prev").disabled = doc.page === 0;
  one("#next").disabled = doc.page === doc.pages - 1;
  one('[data-open="Page"]').textContent = (doc.page + 1) + " / " + doc.pages;
  one("#zoom").textContent = zoom;
}

async function display(state, fresh = false) {
  const reset = fresh || doc?.page !== state.page;
  doc = state;
  if (fresh) {
    view = "Read";
    zoom = fits[0];
    selected = "Pan";
    showPages = true;
  }
  one("#start").hidden = true;
  one("#window").hidden = false;
  if (dialog.open) dismiss();
  updateHeader();
  toolbar();
  generation++;
  geometry = null;
  picture.removeAttribute("src");
  picture.alt = "Page " + (doc.page + 1);
  const frame = request("render", { page: doc.page, width: 1440 });
  arrange();
  geometry = await frame;
  picture.src = geometry.image;
  fitPage();
  if (reset) paper.scrollTo(0, 0);
  if (state.warning) openSheet("Recovery", state.warning);
  else if (fresh && state.readOnly) status("Signed PDF · Read only");
}

// Keep a bounded neighbourhood of thumbnails, even for very long files.
function thumbnails() {
  const key = [generation, doc.page].join("/");
  if (key === previousThumbs) return;
  previousThumbs = key;
  const list = one("#thumbs");
  list.replaceChildren();
  const first = Math.max(0, Math.min(doc.page - 3, doc.pages - 7));
  const last = Math.min(first + 7, doc.pages);
  for (let page = first; page < last; page++) {
    const entry = document.createElement("button");
    entry.dataset.page = page;
    entry.textContent = page + 1;
    entry.setAttribute("aria-label", "Page " + (page + 1));
    mark(entry, page === doc.page);
    list.append(entry);
  }
  loadThumbnails(list, key);
}

async function loadThumbnails(list, key) {
  for (const entry of Array.from(list.children)) {
    if (key !== previousThumbs || !entry.isConnected) break;
    const page = Number(entry.dataset.page);
    try {
      const { image } = await request("render", { page, width: 180 });
      const thumb = new Image();
      thumb.alt = "";
      thumb.src = image;
      entry.prepend(thumb);
    } catch {
      // The numbered button stays usable even without a preview.
    }
  }
  list.querySelector("[aria-current]")?.scrollIntoView({ block: "nearest" });
}

function fitPage() {
  if (!geometry) return;
  const inset = parseFloat(getComputedStyle(paper).paddingLeft) * 2;
  const { width, height } = geometry;
  const across = (paper.clientWidth - inset) / width;
  const down = (paper.clientHeight - inset) / height;
  const ratio = zoom === "Fit page" ? Math.min(across, down) : across;
  const percent = zoom === "Actual size" ? 100 : parseFloat(zoom);
  const scale = Number.isFinite(percent) ? percent / 100 : ratio;
  const factor = Math.min(scale, 32000 / Math.max(width, height));
  sheet.style.width = Math.max(1, width * factor) + "px";
  sheet.style.height = Math.max(1, height * factor) + "px";
  paper.classList.toggle("inking", view === "Edit" && selected !== "Pan");
}

async function go(page) {
  if (!doc || page < 0 || page >= doc.pages) return;
  await display(await request("go", { page }));
}

async function change(op, fields = {}) {
  await display(await request(op, fields));
}

async function save() {
  const name = doc.name.replace(/\.pdf$/i, "") + " copy.pdf";
  doc = await request("save", { name });
  updateHeader();
  if (dialog.open) dismiss();
  if (doc.warning) openSheet("Recovery", doc.warning);
  else status("Copy saved");
}
