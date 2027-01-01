// Dialogs are bottom sheets on phones and anchored choices on wide tablets.
"use strict";

let submit;
let draftText;
let returning;

function anchor() {
  if (opener?.isConnected && opener.offsetWidth) return opener;
  const available = one("#window").querySelectorAll("[data-open]");
  const target = Array.from(available).find(button =>
    button.dataset.open === menu && button.offsetWidth);
  if (target) return target;
  if (!doc) return Array.from(one("#start").querySelectorAll("button"))
    .find(item => item.offsetWidth);
  if (variants[menu] && one('[data-open="Tools"]').offsetWidth) {
    return one('[data-open="Tools"]');
  }
  return one('[data-open="More"]');
}

function position() {
  const button = anchor();
  if (opener !== button) opener?.removeAttribute("aria-expanded");
  opener = button;
  button.setAttribute("aria-expanded", "true");
  dialog.style.removeProperty("inset");
  if (root.dataset.layout !== "wide") return;
  const box = button.getBoundingClientRect();
  const frame = one("#window").getBoundingClientRect();
  const x = Math.min(box.left, frame.right - dialog.offsetWidth);
  const y = Math.min(box.bottom, frame.bottom - dialog.offsetHeight);
  dialog.style.inset = Math.max(frame.top, y) + "px auto auto " +
    Math.max(frame.left, x) + "px";
}

function paragraph(text) {
  const p = document.createElement("p");
  p.textContent = text;
  choices.append(p);
}

function openSheet(name, message) {
  menu = name;
  submit = draftText = returning = null;
  choices.replaceChildren();
  choices.scrollTop = 0;
  one("#heading").textContent = name;
  one("#error").hidden = true;
  if (message) paragraph(message);
  if (!dialog.open) dialog.showModal();
  one("#close").focus();
  position();
}

function dismiss() {
  const target = anchor();
  opener?.removeAttribute("aria-expanded");
  dialog.close();
  releaseOffer();
  if (geometry) scheduleDetail();
  menu = opener = returning = null;
  choices.replaceChildren();
  target.focus({ preventScroll: true });
}

function cancel() {
  if (returning) return returning();
  if (!draftText || draftText.value === draftText.defaultValue) {
    return dismiss();
  }
  const kept = Array.from(choices.children);
  const previous = menu;
  const entry = draftText;
  const resume = submit;
  openSheet("Discard changes?", "The text you entered has not been applied.");
  draftText = entry;
  row("Keep editing");
  danger("Discard text");
  returning = () => {
    openSheet(previous);
    choices.replaceChildren(...kept);
    submit = resume;
    draftText = entry;
    draftText.focus();
  };
}

function row(text, active = false, action = text) {
  const button = document.createElement("button");
  button.dataset.action = action;
  button.textContent = text;
  mark(button, active);
  choices.append(button);
  return button;
}

function danger(text) {
  row(text).className = "danger";
}

function list(names, active) {
  names.forEach(name => {
    const button = row(name, active === name);
    if (variants[menu] || name === "Undo" || name === "Redo") {
      button.disabled = unavailable(name);
    }
  });
}

function field(label, type, value, callback) {
  const box = document.createElement("label");
  box.textContent = label;
  const entry = document.createElement(type === "text" ? "textarea" : "input");
  if (type !== "text") entry.type = type;
  entry.defaultValue = value;
  entry.maxLength = 4096;
  if (type === "number") {
    entry.min = 1;
    entry.max = doc.pages;
    entry.inputMode = "numeric";
  } else if (type === "text") {
    draftText = entry;
  }
  box.append(entry);
  choices.append(box);
  submit = async () => {
    entry.readOnly = true;
    try {
      await callback(entry.value);
    } finally {
      entry.readOnly = false;
    }
  };
  const name = { search: "Find", number: "Go", text: "Apply" }[type];
  row(name, false, "Submit").className = "primary";
  position();
  entry.focus();
  return entry;
}

function fileMenu() {
  paragraph(doc.name + (doc.readOnly ? " · Read only" : ""));
  if (view === "Edit" && selected !== "Pan" && geometry) {
    row("Place " + selected.toLowerCase()).onclickAction = positionMark;
  }
  list(["Save a copy", "Open PDF", "Undo", "Redo", "Page", "Zoom",
    "Theme", "Help", "Close document"]);
}

// A coordinate alternative to aiming a pointer, including the second corner.
function positionMark() {
  const prompt = corner?.generation === generation
    ? "Choose the opposite corner." : "Choose a point on this page.";
  openSheet("Place " + selected.toLowerCase(),
    prompt + " Use percentages measured from the top left.");
  const axis = name => {
    const label = document.createElement("label");
    label.textContent = name;
    const field = document.createElement("input");
    Object.assign(field, { type: "number", min: 0, max: 100, value: 50 });
    field.required = true;
    label.append(field);
    choices.append(label);
    return field;
  };
  const left = axis("From left (%)");
  const top = axis("From top (%)");
  submit = () => {
    if (!left.reportValidity() || !top.reportValidity()) return;
    dismiss();
    return markAt(left.valueAsNumber / 100, top.valueAsNumber / 100);
  };
  row("Place", false, "Submit");
  position();
  left.focus();
}

function help() {
  const version = getComputedStyle(root).getPropertyValue("--version");
  paragraph("Bear PDF " + version + " · GPL-3.0-only");
  row("About").onclickAction = about;
  row("Privacy policy").onclickAction = privacy;
  row("Open-source licenses").onclickAction = licenses;
  paragraph("Open one unprotected PDF up to 32 MiB and 500 pages. " +
    "Signed files open read-only. Use More → Save a copy to export.");
  paragraph("The reader may stop if a PDF takes too long or needs too " +
    "much memory. If recovery stops, you can save the unchanged draft " +
    "without opening it. Treat that copy as untrusted.");
  paragraph("Read shows page text, notes and search. In Edit choose a tool " +
    "and tap the page. Tap opposite corners for a shape or highlight. " +
    "Choose Pan to stop marking. Pinch or use Zoom. Pages moves the " +
    "page. Forms shows fields on the current page.");
  paragraph("With an Edit tool selected, More → Place lets you enter " +
    "a position without tapping the page. Use it twice for two corners.");
  paragraph("Use More for page navigation, zoom and undo. Ctrl or Command " +
    "with O opens a file, S saves a copy, F finds text and Z undoes. " +
    "Use Ctrl or Command with 0 to fit the page. Use the arrow keys " +
    "or Page Up and Page Down for pages, F1 for Help and Escape to close.");
}

function themeMenu() {
  const chosen = root.dataset.theme === "dark" ? "Dark" : "Light";
  list(["System", "Light", "Dark"], automatic ? "System" : chosen);
}

async function showMenu(name, button) {
  if (!dialog.open) opener = button;
  openSheet(name);
  if (variants[name]) list(variants[name], current[name] || variants[name][0]);
  else if (name === "Views") list(viewNames, view);
  else if (name === "More") fileMenu();
  else if (name === "Zoom") {
    list(["Zoom in", "Zoom out", ...fits], zoom);
  } else if (name === "Theme") themeMenu();
  else if (name === "Tools") choices.append(...overflow.map(tool));
  else if (name === "Help") help();
  else return interactiveSheet(name);
  position();
  const first = choices.querySelector("[aria-current], button:enabled");
  first?.focus({ preventScroll: true });
}

async function interactiveSheet(name) {
  if (name === "Find") return field("Search for", "search", "", findPages);
  if (name === "Page") {
    const label = "Page number (1–" + doc.pages + ")";
    field(label, "number", doc.page + 1, jump);
    const prev = row("Previous page");
    prev.disabled = doc.page === 0;
    row("Next page").disabled = doc.page + 1 === doc.pages;
  } else if (name === "Page text") {
    const reply = await request("text", { page: doc.page });
    paragraph(reply.text || "No selectable text on this page.");
    choices.focus({ preventScroll: true });
  } else if (name === "Notes") {
    const { notes } = await request("notes");
    if (!notes.length) paragraph("No notes on this page.");
    notes.forEach(note => paragraph([note.kind, note.text].join(" ")));
  } else if (name === "Fill fields") {
    const { fields } = await request("forms");
    if (!fields.length) paragraph("No form fields on this page.");
    fields.forEach(f => {
      const label = [f.label || "Field", f.value].filter(Boolean).join(" · ");
      row(label, false, "Field").onclickAction = () => form(f);
    });
  }
  position();
}

function jump(value) {
  const number = Number(value);
  if (!Number.isInteger(number) || number < 1 || number > doc.pages) {
    throw Error("Enter a page number between 1 and " + doc.pages + ".");
  }
  return go(number - 1);
}

async function findPages(query) {
  const { matches } = await request("search", { query });
  openSheet("Results");
  if (!matches.length) paragraph("No pages contain those words.");
  for (const page of matches) {
    row("Page " + (page + 1), false, "Match").dataset.page = page;
  }
  position();
}

function form(item) {
  const fill = fields => change("fill", { field: item.id, ...fields });
  openSheet("Field");
  if (item.label) paragraph(item.label);
  if (item.kind === "text") {
    return field("Value", "text", item.value, value => fill({ value }));
  }
  if (item.kind === "choice") {
    for (const { index, label } of item.choices) {
      const option = row(label, index === item.selected, "Option");
      option.onclickAction = () => fill({ index });
    }
  } else {
    row("Select").onclickAction = () => fill({ value: "on" });
    row("Clear").onclickAction = () => fill({ value: "" });
  }
  position();
}
