"""Exercise host events with the production UI and the native Rust engine."""

import unittest
from uuid import uuid4

from playwright.sync_api import sync_playwright
from pypdf import PdfReader
from reader import Reader


class DeviceEvents(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        api = sync_playwright().start()
        cls.addClassCleanup(api.stop)
        cls.app = Reader(api)
        cls.addClassCleanup(cls.app.browser.close)

    def setUp(self):
        self.app.cancel = False
        self.app.failure = None
        self.app.offer = None
        self.page = self.app.open(ios="apple" in self.id())
        self.js = self.page.evaluate
        self.tap = self.app.tap
        self.original = self.app.input.read_bytes()
        self.app.calls.clear()

    def tearDown(self):
        self.page.close()
        self.assertEqual([], self.app.errors)
        self.assertEqual(self.original, self.app.input.read_bytes())

    def offer(self):
        self.app.offer = str(uuid4())
        self.js("value => bearIncoming(value)", self.app.offer)
        self.app.wait()

    def test_start_failure_hides_open_until_recovery_check(self):
        self.app.failure = "start"
        self.page.reload()
        self.app.wait()
        self.assertTrue(self.js("stopped && !doc"))
        self.assertFalse(self.page.locator("#start .primary").is_visible())
        self.app.failure = None
        self.tap("Restart reader")
        self.assertTrue(self.js("!stopped"))

    def test_apple_failed_export_while_switching_keeps_draft(self):
        self.tap("Pages")
        self.tap("Rotate, Rotate left")
        draft = self.app.root / "recovery.pdf"
        edits = draft.read_bytes()
        self.offer()
        self.app.failure = "save"
        self.tap("Save a copy and open")
        self.assertTrue(self.js("doc.dirty && dialog.open"))
        self.assertEqual(edits, draft.read_bytes())
        self.assertNotIn("open", self.app.calls)
        self.app.failure = None
        self.tap("Save a copy and open")
        self.assertFalse(draft.exists())
        self.assertEqual(270, PdfReader(self.app.output).pages[0].rotation)
        self.assertEqual("Incoming.pdf", self.js("doc.name"))

    def test_modal_queued_open_and_cancelled_save(self):
        self.tap("Forms")
        self.tap("Fill fields")
        self.tap("Text · Sample")
        field = self.page.locator("dialog textarea")
        field.fill("Retained")
        self.offer()
        self.assertEqual("Retained", field.input_value())
        self.assertNotIn("open", self.app.calls)
        self.tap("Apply")
        self.app.cancel = True
        self.tap("Save a copy and open")
        self.assertTrue(self.js("doc.dirty"))
        self.tap("Keep current PDF")
        self.app.until("pending.size === 0")
        self.assertIsNone(self.app.offer)
        self.assertNotIn("open", self.app.calls)
        self.assertEqual("decline", self.app.calls[-1])

    def test_apple_only_latest_offer_survives_replacement(self):
        self.offer()
        self.offer()
        self.tap("Open PDF")
        self.assertNotIn("open", self.app.calls)
        self.tap("Open PDF")
        self.assertEqual("Incoming.pdf", self.js("doc.name"))
        self.assertEqual(1, self.app.calls.count("open"))

    def test_cold_offer_waits_for_draft_decision(self):
        self.app.dispatch({"op": "close", "discard": True})
        draft = self.app.root / "recovery.pdf"
        draft.write_bytes(self.original)
        self.addCleanup(draft.unlink, missing_ok=True)
        self.page.reload()
        self.app.wait()
        self.offer()
        self.assertTrue(self.js("recoveryPending && !doc"))
        self.assertNotIn("open", self.app.calls)
        self.tap("Discard recovery copy…")
        self.tap("Delete recovery copy")
        self.app.until("doc?.name === 'Incoming.pdf'")
        self.assertEqual(1, self.app.calls.count("open"))

    def test_failed_incoming_read_keeps_current_file(self):
        self.tap("Next page")
        self.offer()
        self.app.failure = "open"
        self.tap("Open PDF")
        self.assertTrue(self.js("doc.page === 1 && dialog.open"))
        self.assertEqual("Notes.pdf", self.js("doc.name"))
        self.assertEqual("Storage unavailable", self.js("one('#error').textContent"))

    def zoom_detail(self):
        self.js("scaleAt(500, 180, 270)")
        self.app.until("!!one('#detail')")

    def test_pan_draws_only_visible_detail_and_preserves_touch(self):
        self.zoom_detail()
        self.assertTrue(self.js("""() => {
            const tile = one('#detail');
            return tile.naturalWidth <= 2048 &&
              tile.naturalWidth * tile.naturalHeight <= 2000000 &&
              tile.width <= paper.clientWidth + 1 &&
              tile.width < picture.width &&
              getComputedStyle(tile).pointerEvents === 'none';
        }"""))
        before = self.js("one('#detail').style.left")
        self.js("paper.scrollLeft = paper.scrollWidth")
        self.app.until(f"one('#detail')?.style.left !== '{before}'")
        self.tap("Next page")
        self.assertEqual(1, self.js("doc.page"))
        self.js("bearMemoryPressure()")
        self.assertTrue(self.js("!one('#detail') && nearby.size === 0"))

    def test_inflight_detail_cannot_replace_a_newer_view(self):
        self.js("""() => {
            const post = BearAndroid.postMessage;
            BearAndroid.postMessage = raw => {
                const cmd = JSON.parse(raw);
                if (cmd.region) window.delayed = cmd;
                else post(raw);
            };
            scaleAt(500, 180, 270);
        }""")
        self.app.until("!!window.delayed")
        self.js("""() => {
            bearMemoryPressure();
            bearReceive(delayed.id, {ok:true, image:picture.src});
        }""")
        self.app.until("pending.size === 0")
        self.assertTrue(self.js("!one('#detail') && !!picture.naturalWidth"))

    def test_cached_neighbor_is_invalidated_by_edits(self):
        self.tap("Next page")
        self.assertTrue(self.js("nearby.has(0)"))
        self.tap("Previous page")
        self.assertEqual(1, self.app.calls.count("render"))
        self.tap("Pages")
        self.tap("Rotate, Rotate left")
        self.assertTrue(self.js("nearby.size === 0"))
        self.tap("Next page")
        self.assertEqual(3, self.app.calls.count("render"))

    def test_apple_page_announcement_and_keyboard_position(self):
        self.page.keyboard.press("PageDown")
        self.app.ready()
        self.assertIn("Page 2 of 3", self.js("one('#reading').textContent"))
        self.tap("Page text")
        self.assertTrue(self.js("document.activeElement === choices"))
        self.assertIn("Alpine lake", self.js("choices.textContent"))
        self.page.keyboard.press("Escape")
        self.tap("Edit")
        self.tap("Text, Text")
        self.tap("More")
        self.tap("Place text")
        self.page.get_by_label("From left (%)").fill("35")
        self.page.get_by_label("From top (%)").fill("20")
        self.page.keyboard.press("Enter")
        self.app.wait()
        self.page.locator("dialog textarea").fill("Waypoint")
        self.tap("Apply")
        self.assertIn("unsaved", self.js("one('#reading').textContent"))
        self.assertTrue(self.js("doc.dirty && doc.undo"))

    def test_pen_and_theme_follow_system(self):
        self.js("""() => {
            BearAndroid.setChrome = (dark, color) => window.bar = {dark, color};
            followSystem();
        }""")
        self.assertTrue(self.js("bar.dark && !!bar.color"))
        self.page.emulate_media(color_scheme="light")
        self.app.until("bar.dark === false")
        self.tap("Edit")
        self.tap("Text, Text")
        box = self.page.locator("#picture").bounding_box()
        session = self.page.context.new_cdp_session(self.page)
        for kind, buttons in (("mousePressed", 1), ("mouseReleased", 0)):
            session.send("Input.dispatchMouseEvent", {
                "type": kind, "button": "left", "buttons": buttons,
                "x": box["x"] + 60, "y": box["y"] + 60,
                "pointerType": "pen", "clickCount": 1,
            })
        self.assertTrue(self.js("dialog.open && menu === 'Add text'"))
        self.tap("Close")
        self.assertFalse(self.js("doc.dirty"))

    def test_keyboard_zoom_fit_and_large_type_dialog(self):
        self.js("bearTextScale(2)")
        self.page.keyboard.press("Control+=")
        self.assertTrue(self.js("zoom.endsWith('%')"))
        self.page.keyboard.press("Control+0")
        self.assertEqual("Fit page", self.js("zoom"))
        self.page.keyboard.press("F1")
        self.assertTrue(self.js("dialog.open && menu === 'Help'"))
        self.assertTrue(self.js("choices.scrollWidth <= choices.clientWidth"))
        self.page.keyboard.press("Escape")
        self.assertFalse(self.js("dialog.open"))

    def test_apple_help_offline_licenses_and_privacy(self):
        self.page.context.set_offline(True)
        self.tap("More")
        self.tap("Help")
        self.tap("Privacy policy")
        text = self.js("choices.textContent")
        for term in ["recovery", "provider", "public", "xTheBearx"]:
            self.assertIn(term, text)
        self.tap("Close")
        self.tap("More")
        self.tap("Help")
        self.tap("About")
        self.tap("Open-source licenses")
        self.assertGreater(self.js("bearNotices.length"), 100)
        self.tap("Bear PDF")
        self.assertIn("GNU GENERAL PUBLIC LICENSE", self.js("choices.textContent"))
        self.tap("All licenses")
        self.page.get_by_label("Filter by name").fill("Inter")
        self.tap("Inter")
        self.assertIn("OFL", self.js("choices.textContent"))
        self.assertEqual(0, self.js("choices.querySelectorAll('a').length"))

    def test_apple_timeout_retains_text_until_explicit_restart(self):
        self.tap("Edit")
        self.tap("Text, Text")
        self.page.locator("#picture").tap(position={"x": 60, "y": 60})
        self.page.locator("dialog textarea").fill("Unsaved words")
        self.js("""() => {
            const host = webkit.messageHandlers.bear;
            const original = host.postMessage;
            host.postMessage = raw => {
                host.postMessage = original;
                bearReceive(JSON.parse(raw).id, {timeout:true});
            };
        }""")
        self.tap("Apply")
        entry = self.page.locator("#retained textarea")
        self.assertTrue(entry.is_visible())
        self.assertEqual("Unsaved words", entry.input_value())
        self.tap("Restart reader")
        self.tap("Keep text")
        self.assertEqual("Unsaved words", entry.input_value())
        self.tap("Restart reader")
        self.tap("Clear text and restart")
        self.assertFalse(entry.is_visible())
        self.assertEqual("", entry.input_value())
        self.assertNotIn("mark", self.app.calls)

    def test_apple_long_form_label_scrolls_below_close(self):
        self.page.set_viewport_size({"width": 320, "height": 530})
        self.js("""() => {
            bearTextScale(2);
            form({label:"Billing address ".repeat(15), kind:"text", value:""});
            bearKeyboard(200);
        }""")
        self.page.set_viewport_size({"width": 320, "height": 330})
        self.assertTrue(self.js("one('#close').getBoundingClientRect().top >= 0"))
        self.assertGreater(self.js("choices.clientHeight"), 48)
        self.assertIn("Billing address", self.js("choices.textContent"))
        self.page.locator("dialog textarea").fill("Test")
        self.tap("Close")
        self.js("bearReceive(0, {workerLost:true})")
        self.assertEqual("Test", self.js("one('#retained textarea').value"))
