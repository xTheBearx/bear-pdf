"""Keep the desktop paint comparison meaningful across release versions."""

import tempfile
import unittest
from pathlib import Path

from integration.desktop_appearance import match_reference_version


class ReferenceVersion(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.app = self.root / "crates/bear-pdf"
        self.app.mkdir(parents=True)
        self.manifest = self.app / "Cargo.toml"
        self.manifest.write_text(
            '[package]\nname = "bear-pdf"\nversion.workspace = true\n'
        )
        self.workspace = self.root / "Cargo.toml"
        self.workspace.write_text('[workspace.package]\nversion = "0.1.4"\n')
        self.lock = self.root / "Cargo.lock"
        self.other = '[[package]]\nname = "bear-pdf-core"\nversion = "0.1.4"\n'
        self.lock.write_text(
            '[[package]]\nname = "bear-pdf"\nversion = "0.1.4"\n' + self.other
        )

    def test_only_reference_binary_version_changes(self):
        original = self.workspace.read_bytes()
        match_reference_version(self.root, "0.1.5")
        self.assertEqual(self.workspace.read_bytes(), original)
        self.assertIn('version = "0.1.5"', self.manifest.read_text())
        self.assertEqual(self.lock.read_text(), (
            '[[package]]\nname = "bear-pdf"\nversion = "0.1.5"\n' + self.other
        ))

    def test_unexpected_lockfile_fails_before_modifying_the_manifest(self):
        original = self.manifest.read_bytes()
        self.lock.write_text(self.other)
        with self.assertRaises(ValueError):
            match_reference_version(self.root, "0.1.5")
        self.assertEqual(self.manifest.read_bytes(), original)
