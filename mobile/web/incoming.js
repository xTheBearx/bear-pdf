// Native owns the URL and consumes an opaque offer only once. Never close the
// old document just to try a new one. Rust swaps sessions after validation.
"use strict";

let offered;
let promptToken;

window.bearIncoming = token => {
  if (typeof token !== "string" || !/^[0-9a-f-]{36}$/i.test(token)) return;
  offered = token;
  if (recoveryPending || stopped) {
    status("Finish recovery before opening the next PDF.");
  }
  checkIncoming();
};

function checkIncoming() {
  if (!offered || busy || stopped || recoveryPending || dialog.open) return;
  const token = offered;
  offered = null;
  if (!doc) {
    perform(() => openDocument(token));
    return;
  }
  promptToken = token;
  const message = doc.dirty
    ? "Save a copy of your changes before opening the other PDF."
    : "Switch from " + doc.name + " to the PDF sent to Bear PDF?";
  openSheet("Open another PDF?", message);
  row("Keep current PDF", false, "Keep");
  const action = doc.dirty ? "Save a copy and open" : "Open PDF";
  row(action).onclickAction = () => acceptOffer(token);
  position();
}

async function acceptOffer(token) {
  // An offer can be replaced while a prompt or a system picker is active.
  if (offered) return dismiss();
  if (doc.dirty) {
    await save(true);
    if (doc.warning) releaseOffer();
    if (doc.dirty || doc.warning) return;
    if (offered) return dismiss();
  }
  promptToken = null;
  if (dialog.open) dismiss();
  return openDocument(token);
}

function releaseOffer() {
  const token = promptToken;
  promptToken = null;
  if (token && !stopped && !offered) {
    request("decline", { incoming: token }).catch(() => {});
  }
  queueMicrotask(checkIncoming);
}
