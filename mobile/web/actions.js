// One command path for touch, an attached keyboard and assistive technology.
"use strict";

let corner = null;

function switchView(name) {
  if (dialog.open) dismiss();
  view = name;
  corner = null;
  toolbar();
  arrange();
}

function confirmClose(action) {
  if (!doc.dirty) return finishClose(action);
  const message = "Save a copy of " + doc.name + " before leaving?";
  openSheet("Unsaved changes", message);
  row("Keep editing", false, "Keep");
  row("Save a copy").onclickAction = async () => {
    await save();
    if (!doc.dirty && !doc.warning) await finishClose(action);
  };
  danger("Discard changes");
  one(".danger").onclickAction = () => finishClose(action, true);
  position();
}

async function finishClose(action, discard = false) {
  await request("close", { discard });
  if (dialog.open) dismiss();
  start();
  if (action === "Open PDF") await openDocument();
}

async function openDocument(incoming) {
  const result = await request("open", incoming ? { incoming } : {});
  corner = null;
  await display(result, true);
}

async function application(name) {
  switch (name) {
    case "Open PDF":
      if (recoveryPending || stopped) return;
      if (doc?.dirty) return confirmClose(name);
      return openDocument();
    case "Save a copy": return save();
    case "Close document": return confirmClose(name);
    case "Select text":
      one("#retained textarea").focus();
      return one("#retained textarea").select();
    case "Restart":
      if (one("#retained").hidden) return begin();
      openSheet("Restart reader?", "The text shown here will be cleared.");
      row("Keep text", false, "Keep");
      danger("Clear text and restart");
      return;
    case "Clear text and restart":
      dismiss();
      one("#retained textarea").value = "";
      one("#retained").hidden = true;
      return begin();
    case "Export draft":
      await request("save", { draft: true, name: "Unverified draft.pdf" });
      status("Copy saved. The original draft is still here.");
      return;
    case "Recover": return display(await request("recover"), true);
    case "Discard draft":
      openSheet("Delete recovery copy?", "This cannot be undone.");
      row("Keep copy", false, "Keep");
      danger("Delete recovery copy");
      return;
    case "Delete recovery copy":
      await request("discard", { confirmed: true });
      dismiss();
      return start();
    default: return navigationAction(name);
  }
}

function navigationAction(name) {
  switch (name) {
    case "Undo": case "Redo":
      corner = null;
      return change(name.toLowerCase());
    case "Previous page": return go(doc.page - 1);
    case "Next page": return go(doc.page + 1);
    case "Keep": return dismiss();
    case "Keep editing": return returning();
    case "Discard text": return dismiss();
    case "Submit": return submit();
    default: return showMenu(name);
  }
}

async function command(action) {
  if (dialog.open) dismiss();
  corner = null;
  if (action.startsWith("Rotate ")) {
    await change("rotate", { turns: action === "Rotate left" ? -1 : 1 });
  } else if (action.startsWith("Move ")) {
    const offset = action === "Move earlier" ? -1 : 1;
    await change("move", { to: doc.page + offset });
  } else if (action === "Delete page") {
    const title = "Delete page " + (doc.page + 1) + "?";
    openSheet(title, "You can undo this change.");
    row("Keep page", false, "Keep");
    danger("Delete this page");
    one(".danger").onclickAction = () => change("delete", { confirmed: true });
    position();
    return;
  } else if (view === "Edit") {
    chooseMark(action);
  } else {
    return showMenu(action);
  }
  const group = Object.keys(variants).find(k => variants[k].includes(action));
  focusTool(group ? group + ", " + action : action);
}

function chooseMark(action) {
  selected = action;
  toolbar();
  arrange();
  if (selected === "Pan") return;
  status(["Text", "Note"].includes(action)
    ? "Tap the page to place " + action.toLowerCase()
    : "Tap two opposite corners on the page");
}

function choice(button) {
  const name = button.dataset.action;
  if (button.onclickAction) return button.onclickAction();
  if (menu === "Views") return switchView(name);
  if (variants[menu]) {
    current[menu] = name;
    return command(name);
  }
  if (menu === "Zoom") {
    dismiss();
    if (name === "Zoom in") return stepZoom(1.25);
    if (name === "Zoom out") return stepZoom(0.8);
    zoom = name;
    updateHeader();
    arrange();
    return;
  }
  if (menu === "Theme") {
    automatic = name === "System";
    root.dataset.theme = name.toLowerCase();
    followSystem();
    dismiss();
    return;
  }
  return application(name);
}

function activate(button) {
  if (button.dataset.open) return showMenu(button.dataset.open, button);
  if (button.dataset.view) return switchView(button.dataset.view);
  if (button.dataset.command) return command(button.dataset.command);
  if (button.dataset.page) return go(Number(button.dataset.page));
  if (button.dataset.action) return choice(button);
  if (button.id === "prev") return go(doc.page - 1);
  if (button.id === "next") return go(doc.page + 1);
  if (button.id === "close") return cancel();
  if (button.id === "panels") {
    showPages = !showPages;
    arrange();
  }
}

function place(event) {
  if (!geometry || view !== "Edit" || selected === "Pan") return;
  const box = picture.getBoundingClientRect();
  const x = (event.clientX - box.left) / box.width;
  const y = (event.clientY - box.top) / box.height;
  return markAt(x, y);
}

function markAt(x, y) {
  const kind = selected.toLowerCase();
  if (["text", "note"].includes(kind)) {
    openSheet("Add " + kind);
    field(selected, "text", "", text => change("mark", { kind, x, y, text }));
    return;
  }
  if (!corner || corner.generation !== generation) {
    corner = { x, y, generation };
    status("Tap the opposite corner");
    return;
  }
  const from = corner;
  corner = null;
  return change("mark", {
    kind, x: Math.min(from.x, x), y: Math.min(from.y, y),
    w: Math.abs(from.x - x), h: Math.abs(from.y - y),
  });
}

window.bearBack = () => {
  if (busy) return true;
  if (dialog.open) cancel();
  else if (corner) {
    corner = null;
    status("Mark cancelled");
  } else if (doc) perform(() => confirmClose("Close document"));
  else return false;
  return true;
};

function shortcut(event) {
  if (event.key === "Enter" && event.target.closest(".danger")) {
    event.preventDefault();
    return;
  }
  if (event.altKey || event.isComposing || event.repeat) return;
  if (dialog.open) return dialogKey(event);
  if (event.key === "F1") {
    event.preventDefault();
    return perform(() => showMenu("Help", document.activeElement));
  }
  if (!doc) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "o") {
      event.preventDefault();
      perform(() => application("Open PDF"));
    }
    return;
  }
  if (event.key === "Escape" && corner) return window.bearBack();
  documentKey(event);
}

function dialogKey(event) {
  if (event.key === "Enter" && event.target.matches("input") && submit) {
    event.preventDefault();
    perform(submit);
  }
}

function unavailableShortcut(action) {
  return ["Undo", "Redo"].includes(action) && unavailable(action);
}

function documentKey(event) {
  const control = event.ctrlKey || event.metaKey;
  if (control && ["+", "=", "-"].includes(event.key)) {
    event.preventDefault();
    if (!busy) stepZoom(event.key === "-" ? 0.8 : 1.25);
    return;
  }
  if (control && event.key === "0") {
    event.preventDefault();
    if (busy) return;
    zoom = fits[0];
    updateHeader();
    arrange();
    return;
  }
  const standard = { o: "Open PDF", s: "Save a copy", f: "Find",
    z: event.shiftKey ? "Redo" : "Undo", y: "Redo" };
  const plain = {
    ArrowRight: "Next page", ArrowLeft: "Previous page",
    PageDown: "Next page", PageUp: "Previous page",
  };
  const action = control ? standard[event.key.toLowerCase()] : plain[event.key];
  if (!action) return;
  if (unavailableShortcut(action)) return;
  event.preventDefault();
  perform(() => application(action));
}

document.addEventListener("click", event => {
  const button = event.target.closest("button");
  if (button && !button.disabled) perform(() => activate(button));
  else if (event.target === picture) perform(() => place(event));
  else if (event.target === dialog && !busy) cancel();
});
document.addEventListener("keydown", shortcut);
dialog.addEventListener("cancel", event => {
  event.preventDefault();
  if (!busy) cancel();
});
window.addEventListener("resize", arrange);
new ResizeObserver(arrange).observe(one("#window"));
document.fonts.ready.then(arrange);
perform(begin);
