"""Run the mobile UI and Rust library with a temporary picker."""

import atexit
import ctypes
import json
import os
import sys
import tempfile
import time
from pathlib import Path

from reportlab.pdfgen.canvas import Canvas

ROOT = Path(__file__).resolve().parents[2]
# Like a native installation, one Rust process has one recovery directory.
HOME = tempfile.TemporaryDirectory()
atexit.register(HOME.cleanup)
URL = (ROOT / "mobile/web/index.html").as_uri()


def fixture(path):
    pdf = Canvas(str(path), pagesize=(360, 480), invariant=1)
    for page in range(1, 4):
        pdf.setFont("Helvetica-Bold", 22)
        pdf.drawString(32, 424, "Field notes")
        pdf.setFont("Helvetica", 13)
        trail = ["North ridge", "Alpine lake", "Valley"][page - 1]
        pdf.drawString(32, 390, trail)
        pdf.drawString(32, 120, "Trail name")
        pdf.acroForm.textfield(
            name=["Text", "Tools", "Zoom"][page - 1], width=290,
            x=32, y=82, height=28, value="Sample",
        )
        pdf.drawString(32, 32, f"Page {page}")
        pdf.showPage()
    pdf.save()


def library():
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    ext = "dylib" if sys.platform == "darwin" else "so"
    name = "libbear_pdf_mobile." + ext
    if os.name == "nt":
        name = "bear_pdf_mobile.dll"
    dll = ctypes.CDLL(str((target / "debug" / name).resolve()))
    dll.bear_dispatch.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
    dll.bear_dispatch.restype = ctypes.c_void_p
    dll.bear_free.argtypes = [ctypes.c_void_p]
    dll.bear_free.restype = None
    return dll


class Reader:
    def __init__(self, api):
        root = Path(HOME.name)
        self.root = root
        self.dll = library()
        self.input = root / "Notes.pdf"
        self.output = root / "Export.pdf"
        fixture(self.input)
        self.errors = []
        self.cancel = False
        self.calls = []
        self.offer = None
        self.failure = None
        self.browser = api.chromium.launch(
            executable_path=os.environ.get("BEAR_CHROMIUM")
        )

    def dispatch(self, command, path=""):
        raw = json.dumps(command).encode()
        ptr = self.dll.bear_dispatch(raw, str(path).encode())
        try:
            return json.loads(ctypes.string_at(ptr))
        finally:
            self.dll.bear_free(ptr)

    def picker(self, raw):
        command = json.loads(raw)
        op = command["op"]
        self.calls.append(op)
        if op == self.failure:
            return {"ok": False, "error": "Storage unavailable"}
        if "incoming" in command:
            if command.pop("incoming") != self.offer:
                return {"ok": False, "cancelled": True}
            self.offer = None
            if op == "decline":
                return {"ok": True}
            assert op == "open"
            command["name"] = "Incoming.pdf"
            return self.dispatch(command, self.input)
        if op == "start":
            return self.dispatch(command, self.root)
        if op == "open":
            command["name"] = self.input.name
            return self.dispatch(command, self.input)
        if op == "save":
            self.output.unlink(missing_ok=True)
            reply = self.dispatch(command, self.output)
            if not reply["ok"]:
                return reply
            if self.cancel:
                return {"ok": False, "cancelled": True}
            return self.dispatch({"op": "saved"})
        return self.dispatch(command)

    def open(self, width=390, height=792, theme="dark", ios=False):
        self.dispatch({"op": "close", "discard": True})
        self.errors.clear()
        page = self.browser.new_page(
            has_touch=True, color_scheme=theme,
            viewport={"width": width, "height": height},
        )
        self.page = page
        page.set_default_timeout(3500)
        page.on("pageerror", lambda err: self.errors.append(str(err)))
        page.expose_function("native", self.picker)
        host = "window.webkit = {messageHandlers:{bear:host}};" if ios else (
            "window.BearAndroid = host;"
        )
        page.add_init_script("""const host = {postMessage: async raw => {
          window.bearReceive(JSON.parse(raw).id, await window.native(raw));
        }};""" + host)
        page.goto(URL)
        self.wait()
        self.tap("Open PDF")
        page.locator("#picture").wait_for()
        self.ready()
        return page

    def ready(self):
        self.wait()
        self.page.evaluate("document.fonts.ready")
        self.until("picture.complete && picture.naturalWidth")
        self.until("pending.size === 0")

    def until(self, expression):
        deadline = time.monotonic() + 5
        while not self.page.evaluate(expression):
            if time.monotonic() >= deadline:
                raise AssertionError((expression, self.errors, self.calls))
            self.page.evaluate("new Promise(requestAnimationFrame)")

    def wait(self):
        self.until("!busy")

    def tap(self, name):
        host = self.page
        if self.page.locator("dialog").is_visible():
            host = self.page.locator("dialog")
        host.get_by_role("button", name=name, exact=True).tap()
        self.wait()
