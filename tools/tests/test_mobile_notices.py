"""Check license inventory and bundling with a small offline Cargo fixture."""

import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools import mobile_notices as notices


class Notices(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.destination = self.root / "notices.js"
        self.write("LICENSE", "Full terms")
        for name, path in notices.FONTS.items():
            self.write(f"assets/fonts/{path}", name + " terms")
        self.crates = {}

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def crate(self, name, version="1.0"):
        pkg = {
            "name": name,
            "version": version,
            "source": notices.REGISTRY,
            "license": "MIT",
            "license_file": None,
            "repository": "https://example.org/source",
            "manifest_path": str(self.root / name / "Cargo.toml"),
        }
        self.crates[name, version] = pkg
        return pkg

    def decode(self):
        script = self.destination.read_text(encoding="utf-8")
        self.assertIn("const bearNotices =", script)
        self.assertNotIn(str(self.root), script)
        parts = {}
        for line in script.splitlines():
            if line.startswith("  const "):
                name, literal = line[8:-1].split(" = ")
                parts[name] = json.loads(literal)
        blocks = parts["blocks"]
        return {name: [blocks[i] for i in ids] for name, ids in parts["index"]}

    def execute(self, args, **options):
        self.assertIn("--offline", args)
        self.assertIn("--locked", args)
        self.assertEqual(self.root, options["cwd"])
        if args[1] == "metadata":
            return json.dumps({"packages": list(self.crates.values())})
        self.assertEqual("normal", args[args.index("--edges") + 1])
        name = "apple" if "aarch64-apple-ios" in args else "android"
        return f"bear-pdf-mobile v1.0\nshared v1.0 (*)\n{name} v1.0"

    def test_offline_union_excludes_unselected_dependencies(self):
        self.crate("bear-pdf-mobile")["source"] = None
        self.crate("desktop-only")
        for name in ("shared", "apple", "android"):
            self.crate(name)
            self.write(f"{name}/LICENSE", "Shared terms")
        self.write("shared/assets/LICENSE_FOXIT", "Embedded font")
        self.write("android/NOTICE", "Extra notice")

        run = patch.object(subprocess, "check_output", side_effect=self.execute)
        with run:
            notices.write_notices(self.root, self.destination)
        data = self.decode()
        names = ["Bear PDF", "Inter", "JetBrains Mono"]
        names.extend(["android 1.0", "apple 1.0", "shared 1.0"])
        self.assertEqual(names, list(data))
        self.assertIn(notices.REPO, data["Bear PDF"][0])
        self.assertEqual("Full terms", data["Bear PDF"][1])
        self.assertEqual(["Inter terms"], data["Inter"])
        self.assertEqual(["JetBrains Mono terms"], data["JetBrains Mono"])
        self.assertIn("Embedded font", data["shared 1.0"])
        self.assertIn("Extra notice", data["android 1.0"])
        self.assertIn("crates.io/crates/apple/1.0", data["apple 1.0"][0])
        self.assertEqual(1, self.destination.read_text().count("Shared terms"))

    def test_incomplete_cache_gives_fetch_instructions(self):
        error = subprocess.CalledProcessError(101, ["cargo", "metadata"])
        fail = patch.object(subprocess, "check_output", side_effect=error)
        with fail, self.assertRaisesRegex(RuntimeError, "cargo fetch --locked"):
            notices.write_notices(self.root, self.destination)
        self.assertFalse(self.destination.exists())

    def test_custom_license_is_encoded_as_text(self):
        original = '"</script> & \u2028\n\u2029 日本語'
        self.crate("custom")["license_file"] = "terms.md"
        self.write("custom/terms.md", original)
        with patch.object(notices, "target_packages", return_value=self.crates):
            notices.write_notices(self.root, self.destination)
        self.assertIn(original, self.decode()["custom 1.0"])
        self.assertNotIn("</script>", self.destination.read_text())

    def test_missing_and_empty_text_stop_packaging(self):
        self.crate("missing")
        for path in (None, "missing/NOTICE", "missing/LICENSE"):
            if path:
                self.write(path, " " if path.endswith("LICENSE") else "Author")
            with self.assertRaisesRegex(ValueError, "Missing"):
                list(notices.entries(self.root, self.crates))

    def test_reject_custom_path_outside_package(self):
        pkg = self.crate("outside")
        pkg["license_file"] = "../LICENSE"
        with self.assertRaisesRegex(ValueError, "outside"):
            list(notices.notice_files(pkg))

    def test_supplemental_apache_requires_reviewed_version_and_terms(self):
        self.crate("base64")
        self.write("base64/LICENSE-APACHE", "Apache text")
        key = ("jni", "0.22.5")
        pkg = self.crate(*key)
        with self.assertRaisesRegex(ValueError, "Missing"):
            notices.supplemental(key, pkg, self.crates)
        pkg["license"] = "MIT OR Apache-2.0"
        terms = notices.supplemental(key, pkg, self.crates)
        self.assertEqual("Apache text", terms)
        with self.assertRaisesRegex(ValueError, "Missing"):
            notices.supplemental(("jni", "next"), pkg, self.crates)

    def test_shared_allocator_requires_matching_upstream(self):
        self.crate("alloc-no-stdlib")
        self.write("alloc-no-stdlib/LICENSE", "Shared BSD text")
        key = ("alloc-stdlib", "0.2.4")
        pkg = self.crate(*key)
        pkg["license"] = "BSD-3-Clause"
        terms = notices.supplemental(key, pkg, self.crates)
        self.assertEqual("Shared BSD text", terms)
        pkg["repository"] = "https://example.org/another"
        with self.assertRaisesRegex(ValueError, "shared"):
            notices.supplemental(key, pkg, self.crates)

    def test_release_source_link_identifies_the_checkout(self):
        (self.root / ".git").mkdir()
        sha = "a" * 40
        with patch.object(subprocess, "check_output", return_value=sha):
            link = notices.source_url(self.root)
            self.assertTrue(link.endswith("/tree/" + sha))
