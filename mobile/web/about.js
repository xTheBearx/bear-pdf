// Policy and dependency notices are bundled. Render their contents as text.
"use strict";

function about() {
  const version = getComputedStyle(root).getPropertyValue("--version").trim();
  openSheet("About", "Bear PDF " + version);
  paragraph("A local PDF reader and editor by xTheBearx. GPL-3.0-only.");
  paragraph("Support and source code\nhttps://github.com/xTheBearx/bear-pdf");
  paragraph("For updates use the store or download channel you installed from.");
  row("Privacy policy").onclickAction = privacy;
  row("Open-source licenses").onclickAction = licenses;
  position();
}

function privacy() {
  openSheet("Privacy policy");
  for (const block of bearPrivacy.trim().split("\n\n").slice(1)) {
    if (block.startsWith("## ")) {
      const title = document.createElement("h2");
      title.textContent = block.slice(3);
      choices.append(title);
    } else {
      paragraph(block.replaceAll("\n", " "));
    }
  }
  position();
  choices.focus({ preventScroll: true });
}

function licenses(query = "") {
  openSheet("Open-source licenses");
  const label = document.createElement("label");
  label.textContent = "Filter by name";
  const search = document.createElement("input");
  search.type = "search";
  search.value = query;
  label.append(search);
  const matches = document.createElement("div");
  matches.className = "licenses";
  choices.append(label, matches);
  function refresh() {
    matches.replaceChildren();
    const filter = search.value.trim().toLowerCase();
    for (const [title, text] of bearNotices) {
      if (!title.toLowerCase().includes(filter)) continue;
      const button = document.createElement("button");
      button.textContent = title;
      button.dataset.action = "License";
      button.onclickAction = () => {
        openSheet("License", title);
        row("All licenses").onclickAction = () => licenses(search.value);
        paragraph(text);
        position();
      };
      matches.append(button);
    }
    if (!matches.childElementCount) matches.textContent = "No matching licenses.";
    position();
  }
  search.oninput = refresh;
  refresh();
}
