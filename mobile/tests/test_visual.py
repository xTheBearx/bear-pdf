"""Compare both mobile themes against the reviewed images."""

import sys
import unittest
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageChops, ImageFilter, ImageStat
from playwright.sync_api import sync_playwright

from reader import Reader

FRAMES = Path(__file__).with_name("previews")
SIZES = {
    "bottom": (390, 792),
    "rail": (740, 740),
    "wide": (1024, 786),
    "picker": (760, 390),
}


def render():
    frames = {}
    with sync_playwright() as api:
        app = Reader(api)
        for theme in ["light", "dark"]:
            page = app.open(theme=theme)
            # Keep the native tap highlight out of these idle frames.
            page.get_by_role("button", name="Edit", exact=True).click()
            page.mouse.move(1, 1)
            app.wait()
            for layout, (width, height) in SIZES.items():
                page.set_viewport_size(dict(width=width, height=height))
                app.until(f"root.dataset.layout === '{layout}'")
                app.ready()
                page.evaluate("""async () => {
                    const items = Array.from(document.images);
                    await Promise.all(items.map(img => img.decode()));
                    await new Promise(requestAnimationFrame);
                }""")
                frames[f"{layout}-{theme}.png"] = page.screenshot()
            page.close()
            if app.errors:
                raise AssertionError(app.errors)
        app.browser.close()
    return frames


class Visual(unittest.TestCase):
    def test_control_placement_and_state(self):
        for name, png in render().items():
            with self.subTest(name=name):
                with Image.open(FRAMES / name) as baseline:
                    expected = baseline.convert("RGB")
                with Image.open(BytesIO(png)) as image:
                    self.assertEqual(image.size, expected.size)
                    actual = image.convert("RGB")
                    delta = ImageChops.difference(expected, actual)
                mean = max(ImageStat.Stat(delta).mean)
                self.assertLessEqual(mean, 0.5)
                # A thin missing selection line should fail too.
                local = delta.filter(ImageFilter.BoxBlur(2))
                diff = local.point(lambda n: 255 if n > 16 else 0)
                self.assertIsNone(diff.getbbox(), "Changed pixels in " + name)


if __name__ == "__main__":
    if sys.argv[1:] == ["--update"]:
        FRAMES.mkdir(exist_ok=True)
        for filename, data in render().items():
            (FRAMES / filename).write_bytes(data)
    else:
        unittest.main()
