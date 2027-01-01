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

// Only one native job at a time, including background thumbnails. Losing
// the worker invalidates queued jobs as well as the outstanding reply.
let serial = Promise.resolve();
let epoch = 0;
let stopped = false;
let recoveryPending = false;

function interrupted(reply) {
  epoch++;
  stopped = true;
  for (const deliver of pending.values()) deliver({ cancelled: true });
  pending.clear();
  if (dialog.open && draftText && draftText.value !== draftText.defaultValue) {
    one("#retained textarea").value = draftText.value;
    one("#retained").hidden = false;
  }
  if (dialog.open) dismiss();
  start(false, false, reply.error || "PDF processing stopped.");
}

window.bearReceive = (id, response) => {
  const deliver = pending.get(id);
  if (!deliver && id !== 0) return;
  if (response.workerLost || response.timeout) return interrupted(response);
  pending.delete(id);
  if (deliver) deliver(response);
};

function request(op, fields = {}, needed = () => true) {
  const current = epoch;
  const send = () => {
    if (!needed() || current !== epoch || (stopped && op !== "start")) throw null;
    return post(op, fields);
  };
  const result = serial.then(send);
  serial = result.catch(() => {});
  return result;
}

function post(op, fields) {
  const host = window.BearAndroid || window.webkit?.messageHandlers.bear;
  if (!host) throw Error("Open Bear PDF in the installed app.");
  const id = ++nextId;
  const message = JSON.stringify({ ...fields, id, op });
  if (new TextEncoder().encode(message).length > 256 * 1024) {
    throw Error("The command is too large.");
  }
  return new Promise((resolve, reject) => {
    pending.set(id, reply => {
      if (reply.ok) return resolve(reply);
      if (reply.draftBlocked) start(true, true);
      reject(reply.cancelled ? null : Error(reply.error));
    });
    try {
      host.postMessage(message);
    } catch (error) {
      pending.delete(id);
      reject(error);
    }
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
    queueMicrotask(checkIncoming);
    clearTimeout(timer);
    if (one("output").textContent === "Working…") status("");
  }
}

async function begin() {
  let state;
  try {
    state = await request("start");
  } catch (error) {
    // Never expose an open gesture before recovery has been checked.
    if (error) {
      stopped = true;
      start(false, false, error.message || "Could not start the reader.");
    }
    return;
  }
  stopped = false;
  if (state.pages) return display(state, true, true);
  start(state.draft, state.draftBlocked);
}

function start(draft = false, blocked = false, failure = "") {
  clearDetail();
  nearby.clear();
  recoveryPending = draft;
  previousThumbs = "";
  generation++;
  doc = null;
  geometry = null;
  delete root.dataset.layout;
  picture.removeAttribute("src");
  one("#reading").textContent = "";
  one("#thumbs").replaceChildren();
  one(".name").replaceChildren();
  one("#window").hidden = true;
  one("#start").hidden = false;
  const warning = one("#interrupted");
  warning.hidden = !blocked && !failure;
  warning.textContent = failure || (blocked
    ? "Recovery stopped. The draft may be unsafe. Saving it keeps the " +
      "original bytes, including any harmful content."
    : "");
  one('[data-action="Restart"]').hidden = !failure;
  one('[data-action="Export draft"]').hidden = !blocked;
  one('[data-action="Open PDF"]').hidden = draft || !!failure;
  one('[data-action="Recover"]').hidden = !draft || blocked;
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
  picture.alt = "Page " + (doc.page + 1);
  const label = picture.alt + " of " + doc.pages;
  paper.setAttribute("aria-label", label + ". Use Page text to read the words.");
  const reading = doc.name + ", " + label + (doc.dirty ? ", unsaved" : "");
  if (one("#reading").textContent !== reading) one("#reading").textContent = reading;
}

function prepareDisplay(state, fresh) {
  recoveryPending = false;
  doc = state;
  if (fresh) {
    pressure = false;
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
  one("#thumbs").replaceChildren();
  arrange();
}

async function display(state, fresh = false, defer = false, navigating = false) {
  const reset = fresh || doc?.page !== state.page;
  const hit = pageFromCache(state.page, navigating);
  prepareDisplay(state, fresh);
  if (defer) {
    openSheet("Reader restarted", "Choose whether to display the page.");
    row("Show page").onclickAction = () => display(doc);
    row("Save a copy");
    row("Close document");
    return;
  }
  const active = generation;
  const result = hit || await request("render", { page: doc.page, width: 1440 });
  if (active !== generation) return;
  geometry = result;
  picture.src = geometry.image;
  if (geometry.confirmDisplay) {
    try {
      await picture.decode();
    } catch {
      if (active !== generation) return;
      throw Error("Page display failed. Save a copy before closing.");
    }
    if (active !== generation) return;
    await request("displayed");
    if (active !== generation) return;
  }
  arrange();
  if (reset) paper.scrollTo(0, 0);
  if (state.warning) openSheet("Recovery", state.warning);
  else if (fresh && state.readOnly) status("Signed PDF · Read only");
}

// Keep a bounded neighbourhood of thumbnails, even for very long files.
function thumbnails() {
  if (!geometry) return;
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
  if (!pressure) loadThumbnails(list, key);
}

async function loadThumbnails(list, key) {
  for (const entry of Array.from(list.children)) {
    if (key !== previousThumbs || !entry.isConnected) break;
    const page = Number(entry.dataset.page);
    try {
      const { image } = await request("render", {
        page, width: 180, preview: true,
      }, () => key === previousThumbs && !pressure);
      if (key !== previousThumbs) return;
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
  scheduleDetail();
  paper.classList.toggle("inking", view === "Edit" && selected !== "Pan");
}

async function go(page) {
  if (!doc || page < 0 || page >= doc.pages) return;
  await display(await request("go", { page }), false, false, true);
}

async function change(op, fields = {}) {
  await display(await request(op, fields));
}

async function save(keepPrompt = false) {
  const name = doc.name.replace(/\.pdf$/i, "") + " copy.pdf";
  doc = await request("save", { name });
  updateHeader();
  if (dialog.open && !keepPrompt) dismiss();
  if (doc.warning) openSheet("Recovery", doc.warning);
  else status("Copy saved");
}
