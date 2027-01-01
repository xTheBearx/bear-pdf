"""Exercise touch, keyboard, drafts, export and resizing against actual PDFs."""

import unittest
from itertools import product

from playwright.sync_api import sync_playwright
from pypdf import PdfReader
from reader import Reader

SIZES = [
    (320, 480, "bottom"), (599, 792, "bottom"),
    (600, 480, "rail"), (839, 700, "rail"), (840, 480, "wide"),
    (1024, 786, "wide"), (1024, 479, "picker"), (390, 390, "picker"),
]
TARGETS = """() => Array.from(document.querySelectorAll('#window button'))
    .filter(b => b.offsetWidth && !b.closest('aside'))
    .filter(b => b.offsetWidth < 48 || b.offsetHeight < 48 ||
        b.getBoundingClientRect().left < -1 ||
        b.getBoundingClientRect().right > innerWidth + 1 ||
        b.scrollWidth > b.clientWidth + 1)
    .map(b => [b.outerHTML.slice(0, 100), b.offsetWidth, b.scrollWidth])"""


class Mobile(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        api = sync_playwright().start()
        cls.addClassCleanup(api.stop)
        cls.app = Reader(api)
        cls.addClassCleanup(cls.app.browser.close)

    def setUp(self):
        self.app.cancel = False
        self.page = self.app.open(ios="apple" in self.id())
        self.tap = self.app.tap
        self.js = self.page.evaluate
        self.original = self.app.input.read_bytes()

    def tearDown(self):
        self.assertEqual([], self.app.errors)
        self.assertEqual(self.original, self.app.input.read_bytes())
        self.page.close()

    def resize(self, width, height, mode):
        self.page.set_viewport_size({"width": width, "height": height})
        self.app.until("root.dataset.layout === '" + mode + "'")
        self.app.ready()

    def test_layout_boundaries_and_hit_areas(self):
        for scale, size in product([1, 2], SIZES):
            self.js("bearTextScale(" + str(scale) + ")")
            self.resize(*size)
            for view in ["Read", "Edit", "Pages", "Forms"]:
                with self.subTest(scale=scale, size=size, view=view):
                    self.js("switchView('" + view + "')")
                    self.assertEqual([], self.js(TARGETS))
                    self.assertFalse(self.js("paper.offsetHeight < 48"))
                    fits = self.js("picture.width <= paper.clientWidth && "
                                   "picture.height <= paper.clientHeight")
                    self.assertTrue(fits)

    def test_apple_keyboard_keeps_navigation_and_draft(self):
        self.tap("Forms")
        self.tap("Fill fields")
        self.tap("Text · Sample")
        area = self.page.locator("dialog textarea")
        area.fill("Blue route")
        self.js("bearKeyboard(400)")
        self.resize(390, 392, "bottom")
        self.assertEqual(area.input_value(), "Blue route")
        self.page.keyboard.press("Escape")
        self.tap("Keep editing")
        self.assertEqual(area.input_value(), "Blue route")
        self.js("bearKeyboard(0)")
        self.resize(1024, 786, "wide")
        self.tap("Apply")
        self.assertTrue(self.js("doc.dirty"))
        self.tap("More")
        self.tap("Save a copy")
        fields = PdfReader(self.app.output).get_fields()
        self.assertEqual("Blue route", fields["Text"]["/V"])

    def test_page_edit_preserves_original_until_export_confirmed(self):
        self.tap("Pages")
        self.tap("Rotate choices")
        self.tap("Rotate right")
        self.assertTrue(self.js("doc.dirty && doc.undo"))
        self.assertTrue((self.app.root / "recovery.pdf").is_file())
        self.app.cancel = True
        self.tap("More")
        self.tap("Save a copy")
        self.assertTrue(self.js("doc.dirty"))
        self.app.cancel = False
        self.tap("Save a copy")
        self.assertFalse(self.js("doc.dirty"))
        self.assertNotIn("unsaved", self.js("one('#reading').textContent"))
        self.assertFalse((self.app.root / "recovery.pdf").exists())
        exported = PdfReader(self.app.output)
        self.assertEqual(exported.pages[0].rotation, 90)
        self.page.keyboard.press("Control+z")
        self.app.wait()
        self.assertTrue(self.js("doc.redo && doc.dirty"))

    def test_apple_back_and_keyboard_never_confirm_deletion(self):
        self.tap("Pages")
        self.tap("Delete page")
        self.page.locator(".danger").focus()
        self.page.keyboard.press("Enter")
        self.assertTrue(self.js("dialog.open && doc.pages === 3"))
        self.tap("Delete this page")
        self.assertEqual(self.js("doc.pages"), 2)
        self.assertTrue(self.js("bearBack()"))
        self.app.wait()
        self.tap("Keep editing")
        self.assertTrue(self.js("doc.dirty"))
        self.js("bearBack()")
        self.app.wait()
        self.tap("Discard changes")
        self.assertTrue(self.page.locator("#start").is_visible())

    def test_live_resize_of_open_choices(self):
        self.tap("Next page")
        self.tap("Edit")
        self.tap("Shape choices")
        self.resize(1024, 786, "wide")
        self.assertTrue(self.js("dialog.open && doc.page === 1"))
        self.tap("Ellipse")
        self.resize(760, 390, "picker")
        self.tap("Edit")
        self.tap("Read")
        self.tap("Page text")
        self.assertIn("Alpine lake", self.page.locator("#choices").inner_text())
        self.tap("Close")
        self.resize(390, 792, "bottom")
        self.tap("Edit")
        self.assertEqual(self.js("selected"), "Ellipse")
        self.assertEqual(self.js("doc.page"), 1)

    def test_search_then_save_a_real_annotation(self):
        self.tap("Find")
        self.page.locator("input").fill("Valley")
        self.page.keyboard.press("Enter")
        self.app.wait()
        self.tap("Page 3")
        self.assertEqual(self.js("doc.page"), 2)
        self.tap("Edit")
        self.tap("Shape, Rectangle")
        image = self.page.locator("#picture")
        image.tap(position={"x": 35, "y": 105})
        image.tap(position={"x": 130, "y": 137})
        self.app.ready()
        self.tap("More")
        self.tap("Save a copy")
        page = PdfReader(self.app.output).pages[2]
        types = [mark.get_object()["/Subtype"] for mark in page["/Annots"]]
        self.assertIn("/Square", types)

    def test_zoom_does_not_move_controls_or_lose_the_page(self):
        self.tap("Next page")
        controls = self.page.locator("#steps")
        before = controls.bounding_box()
        self.tap("Zoom")
        self.tap("Zoom in")
        self.assertGreater(self.js("picture.width"), 366)
        self.assertEqual(before, controls.bounding_box())
        self.resize(720, 380, "picker")
        self.assertEqual(self.js("doc.page"), 1)
        self.tap("More")
        self.tap("Zoom")
        self.tap("Fit page")
        self.assertTrue(self.js("picture.height <= paper.clientHeight"))

    def test_apple_text_and_cancel_after_typing(self):
        self.tap("Edit")
        self.tap("Text choices")
        self.tap("Note")
        self.page.locator("#picture").tap(position={"x": 80, "y": 80})
        self.page.locator("dialog textarea").fill("Review this turn")
        self.tap("Close")
        self.tap("Keep editing")
        entry = self.page.locator("dialog textarea")
        self.assertEqual("Review this turn", entry.input_value())
        self.tap("Apply")
        self.tap("Read")
        self.tap("Notes")
        notes = self.page.locator("#choices")
        self.assertIn("Review this turn", notes.inner_text())

    def test_distinct_action_and_menu_targets(self):
        self.tap("Pages")
        button = self.page.locator('[data-command="Rotate left"]')
        action = button.bounding_box()
        arrow = self.page.locator('[data-open="Rotate"]').bounding_box()
        mouse = self.page.mouse
        mouse.move(action["x"] + 10, action["y"] + 10)
        mouse.down()
        mouse.move(arrow["x"] + 10, arrow["y"] + 10)
        mouse.up()
        self.assertTrue(self.js("!doc.dirty && !dialog.open"))
        self.tap("Rotate choices")
        self.page.keyboard.press("Escape")
        self.assertTrue(self.js("!dialog.open && !doc.dirty"))
        arrow = self.js("document.activeElement.dataset.open")
        self.assertEqual(arrow, "Rotate")

    def test_worker_loss_clears_queue_and_ignores_stale_success(self):
        self.app.calls.clear()
        self.js("""() => {
          window.realPost = BearAndroid.postMessage;
          BearAndroid.postMessage = raw => {
            window.sent = JSON.parse(raw);
          };
          perform(() => change("rotate", {turns: 1}));
          request("render", {page: 0, width: 180}).catch(() => {});
        }""")
        self.app.until("window.sent && pending.size === 1")
        self.js("""() => {
          bearReceive(sent.id, {workerLost:true, error:"Worker stopped"});
          BearAndroid.postMessage = realPost;
          bearReceive(sent.id, {ok:true, pages:1, dirty:true});
        }""")
        self.app.wait()
        self.assertTrue(self.js("!doc && stopped && !pending.size"))
        self.assertEqual(self.app.calls, [])
        self.tap("Restart reader")
        self.assertEqual(self.app.calls, ["start"])
        self.assertTrue(self.js("dialog.open && !doc.dirty && !geometry"))
        self.tap("Show page")
        self.app.ready()
        self.assertEqual(self.app.calls, ["start", "render"])
        self.js("bearReceive(0, {workerLost:true, error:'Idle loss'})")
        self.assertTrue(self.js("stopped && !doc"))

    def test_apple_timeout_does_not_replay_or_queue_jobs(self):
        self.js("""() => {
          const host = webkit.messageHandlers.bear;
          window.realPost = host.postMessage;
          host.postMessage = raw => {
            const req = JSON.parse(raw);
            bearReceive(req.id, {timeout:true, error:"Reader busy"});
          };
        }""")
        self.app.calls.clear()
        self.tap("Next page")
        self.tap("Restart reader")
        self.assertTrue(self.js("stopped && !busy && !pending.size"))
        warning = self.page.locator("#interrupted")
        self.assertIn("Reader busy", warning.inner_text())
        self.js("() => { webkit.messageHandlers.bear.postMessage = realPost; }")
        self.tap("Restart reader")
        self.assertEqual(self.app.calls, ["start"])
        self.assertEqual(self.js("doc.page"), 0)

    def test_oversized_utf8_request_never_reaches_the_host(self):
        self.app.calls.clear()
        error = self.js("""async () => {
          try { await request("search", {query:"é".repeat(131072)}); }
          catch (err) { return err.message; }
        }""")
        self.assertIn("too large", error)
        self.assertTrue(self.js("!pending.size"))
        self.assertEqual(self.app.calls, [])

    def stage_draft(self, contents):
        self.app.dispatch({"op": "close", "discard": True})
        draft = self.app.root / "recovery.pdf"
        draft.write_bytes(contents)
        self.addCleanup(draft.unlink, missing_ok=True)
        marker = draft.with_suffix(".attempt")
        self.addCleanup(marker.unlink, missing_ok=True)
        self.app.calls.clear()
        self.page.reload()
        self.app.wait()
        self.assertEqual(self.app.calls, ["start"])
        return draft, marker

    def test_apple_confirm_display_after_recovery(self):
        draft, marker = self.stage_draft(self.original)
        self.tap("Recover unsaved changes")
        self.app.ready()
        self.assertEqual(self.app.calls, [
            "start", "recover", "render", "displayed"
        ])
        self.assertTrue(self.js("doc.dirty && picture.naturalWidth > 0"))
        self.assertFalse(marker.exists())
        self.assertTrue(draft.exists())

    def test_interrupted_draft_can_be_saved_without_parsing(self):
        data = b"Incomplete file"
        draft, marker = self.stage_draft(data)
        self.tap("Recover unsaved changes")
        self.assertTrue(marker.exists())
        self.page.reload()
        self.app.wait()
        recover = self.page.locator('[data-action="Recover"]')
        self.assertFalse(recover.is_visible())
        self.assertEqual(self.app.calls, ["start", "recover", "start"])
        self.tap("Save draft without opening")
        self.assertEqual(self.app.output.read_bytes(), data)
        self.assertEqual(self.app.calls[-1], "save")
        self.assertEqual(draft.read_bytes(), data)
        self.tap("Discard recovery copy…")
        self.tap("Keep copy")
        self.assertTrue(marker.exists())
        self.tap("Discard recovery copy…")
        self.tap("Delete recovery copy")
        self.assertFalse(draft.exists())
        self.assertFalse(marker.exists())

if __name__ == "__main__":
    unittest.main()
