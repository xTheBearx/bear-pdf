// Mobile window layout and tools, adapted from the Bear Design sample.
"use strict";

const one = selector => document.querySelector(selector);
const root = document.documentElement;
const nav = one("nav");
const dialog = one("dialog");
const choices = one("#choices");
const views = Array.from(nav.querySelectorAll("[data-view]"));
const viewNames = views.map(button => button.dataset.view);
const commands = {
  Read: ["Find", "Page text", "Notes", "Zoom"],
  Edit: ["Shape", "Text", "Highlight", "Pan"],
  Pages: ["Rotate", "Move", "Delete page"],
  Forms: ["Fill fields", "Page text"],
};
const variants = {
  Text: ["Text", "Note"], Shape: ["Rectangle", "Ellipse"],
  Rotate: ["Rotate left", "Rotate right"],
  Move: ["Move earlier", "Move later"],
};
const current = {};
const fits = ["Fit page", "Fit width", "Actual size", "150%", "200%", "300%"];
let doc = null;
let view = "Read";
let selected = "Pan";
let zoom = fits[0];
let keyboard = 0;
let showPages = true;
let overflow = [];
let opener;
let menu;
let automatic = true;
const system = matchMedia("(prefers-color-scheme: dark)");

function followSystem() {
  if (automatic) root.dataset.theme = system.matches ? "dark" : "light";
  window.BearAndroid?.setChrome?.(root.dataset.theme === "dark",
    getComputedStyle(root).getPropertyValue("--chrome").trim());
}

function size(key) {
  const name = "--size-touch-" + key;
  return parseFloat(getComputedStyle(root).getPropertyValue(name));
}

// Only this mobile entry point interprets window dimensions as navigation.
function layout(width, height) {
  if (height < size("short")) return "picker";
  if (width < size("medium")) return "bottom";
  return width < size("wide") ? "rail" : "wide";
}

function icon(id) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS(svg.namespaceURI, "use");
  svg.setAttribute("aria-hidden", "true");
  if (id === "down") svg.classList.add("arrow");
  use.setAttribute("href", "#" + id);
  svg.append(use);
  return svg;
}

function mark(button, active) {
  if (active) button.setAttribute("aria-current", "page");
  else button.removeAttribute("aria-current");
}

function navigation(mode) {
  const rail = mode === "rail" || mode === "wide";
  const picker = one("#picker");
  const extra = one("nav [data-open]");
  const label = parseFloat(getComputedStyle(views[0]).fontSize);
  const count = one("#window").clientWidth < 14 * label ? 2 : 4;
  const hiddenView = viewNames.indexOf(view) >= count;
  const place = rail ? one("#rail") : one("#bottom");
  if (place !== nav.parentElement) place.append(nav);
  nav.hidden = mode === "picker";
  picker.hidden = !nav.hidden;
  picker.replaceChildren(icon(view.toLowerCase()), view, icon("down"));
  extra.hidden = rail || count >= views.length;
  const name = hiddenView ? view : "Views";
  extra.replaceChildren(icon(hiddenView ? view.toLowerCase() : "bars"), name);
  extra.setAttribute("aria-label", hiddenView ? name + ", all views" : name);
  mark(extra, hiddenView);
  views.forEach((button, index) => {
    button.hidden = !rail && index >= count;
    mark(button, button.dataset.view === view);
  });
}

function arrange() {
  if (!doc) return;
  const frame = one("#window");
  const mode = layout(frame.clientWidth, frame.clientHeight + keyboard);
  root.dataset.layout = mode;
  const wide = mode === "wide";
  const short = mode === "picker";
  const steps = one("#steps");
  const bar = one("#tools");
  const target = wide ? one("#wide-steps") : one("#page-steps");
  const holder = short ? one("#foot") : one("#top");
  if (steps.parentElement !== target) target.append(steps);
  if (bar.parentElement !== holder) holder.append(bar);
  steps.hidden = short;
  one("#zoom").hidden = !wide && frame.clientWidth < 21 * baseSize();
  one('[data-open="Zoom"]').setAttribute("aria-label", "Zoom, " + zoom);
  navigation(mode);
  updateSide(frame, wide);
  const previous = overflow.join();
  fitTools();
  if (dialog.open) restoreMenu(previous);
  fitPage();
}

function updateSide(frame, wide) {
  one("#panels").hidden = !wide;
  const side = one("aside");
  side.hidden = !wide || !showPages;
  if (frame.clientWidth && one("#paper").clientWidth < size("work")) {
    side.hidden = true;
  }
  one("#panels").setAttribute("aria-pressed", String(!side.hidden));
  if (!side.hidden) thumbnails();
}

function restoreMenu(previous) {
  if (menu === "Tools" && previous !== overflow.join()) {
    const previousFocus = document.activeElement;
    const label = previousFocus.getAttribute("aria-label") ||
      previousFocus.textContent;
    if (!overflow.length) {
      dismiss();
      focusTool(label);
      return;
    }
    choices.replaceChildren(...overflow.map(tool));
    const options = Array.from(choices.querySelectorAll("button"));
    const match = options.find(item =>
      (item.getAttribute("aria-label") || item.textContent) === label);
    (match || one("#close")).focus();
  }
  position();
}

function unavailable(action) {
  if (action === "Undo") return !doc.undo;
  if (action === "Redo") return !doc.redo;
  if (doc.readOnly) return !commands.Read.includes(action) && action !== "Pan";
  if (action === "Move earlier") return !doc.page;
  if (action === "Move later") return doc.page + 1 >= doc.pages;
  if (action === "Delete page") return doc.pages === 1;
  return false;
}

function tool(group) {
  const button = document.createElement("button");
  const list = variants[group];
  const action = list ? current[group] || list[0] : group;
  button.dataset.command = action;
  button.disabled = unavailable(action);
  button.textContent = group;
  if (view === "Edit") {
    button.setAttribute("aria-pressed", String(selected === action));
  }
  if (group === "Text") button.prepend(icon("text"));
  if (group === "Shape") button.prepend(icon(action.toLowerCase()));
  if (!list) return button;
  button.setAttribute("aria-label", group + ", " + action);
  const pair = document.createElement("div");
  pair.className = "pair";
  const arrow = document.createElement("button");
  arrow.dataset.open = group;
  arrow.disabled = doc.readOnly || (group === "Move" && doc.pages < 2);
  arrow.setAttribute("aria-label", group + " choices");
  arrow.setAttribute("aria-haspopup", "dialog");
  arrow.append(icon("down"));
  pair.append(button, arrow);
  return pair;
}

function toolbar() {
  const container = one("#groups");
  container.replaceChildren(...commands[view].map(tool));
}

// Move complete groups to Tools, keeping the current tool visible.
function fitTools() {
  const bar = one("#tools");
  const more = bar.lastElementChild;
  const items = Array.from(one("#groups").children);
  items.forEach(item => { item.hidden = false; });
  more.hidden = true;
  overflow = [];
  const reverse = items.map((_, i) => i).reverse();
  const active = i => items[i].querySelector("button") || items[i];
  const rank = i => Number(active(i).getAttribute("aria-pressed") === "true");
  const order = reverse.sort((a, b) => rank(a) - rank(b));
  const gap = parseFloat(getComputedStyle(bar).columnGap);
  const available = bar.clientWidth - gap * 2;
  let used = items.reduce((sum, item) => sum + item.offsetWidth + gap, -gap);
  if (used <= available) return;
  more.hidden = false;
  used += more.offsetWidth + gap;
  for (const i of order) {
    used -= items[i].offsetWidth + gap;
    items[i].hidden = true;
    if (used <= available) break;
  }
  overflow = commands[view].filter((_, i) => items[i].hidden);
}

function focusTool(label) {
  const tools = Array.from(one("#groups").querySelectorAll("button"));
  const match = tools.find(item =>
    (item.getAttribute("aria-label") || item.textContent) === label);
  const target = match?.disabled ? match.nextElementSibling : match;
  if (target?.offsetWidth) target.focus({ preventScroll: true });
}

function baseSize() {
  return parseFloat(getComputedStyle(root).fontSize);
}

window.bearTextScale = scale => {
  if (Number.isFinite(scale) && scale > 0) {
    root.style.setProperty("--scale", scale);
    arrange();
  }
};

window.bearKeyboard = height => {
  keyboard = Math.max(0, height);
  arrange();
  document.activeElement?.scrollIntoView({ block: "nearest" });
};

system.addEventListener("change", followSystem);
followSystem();
