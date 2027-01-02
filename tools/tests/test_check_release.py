"""Exercise the release checks without tagging, networking or installing."""

import hashlib
import re
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools import check_release as release

ROOT = release.ROOT


def change(relative, old, new):
    """Substitute a single input file without modifying the working tree."""
    source = release.document
    path = ROOT / relative
    contents = source(path)
    if old not in contents:
        raise AssertionError(f"Expected {old!r} in {path}")

    def read(item):
        if item == path:
            return contents.replace(old, new, 1)
        return source(item)

    return patch.object(release, "document", read)


class SourceChecks(unittest.TestCase):
    def setUp(self):
        self.version = release.check_versions(ROOT, None)
        self.tag = "v" + self.version

    def test_workspace_and_explicit_tag_agree(self):
        self.assertEqual((self.version, 11), release.check(ROOT, self.tag))

    def test_wrong_tag_and_prerelease_are_refused(self):
        tags = (self.version, self.tag + "-rc.1", self.tag + "0")
        for tag in tags:
            with self.subTest(tag=tag), self.assertRaisesRegex(
                    ValueError, "Requested tag"):
                release.check(ROOT, tag)

    def test_stale_internal_requirement(self):
        manifest = "crates/bear-pdf-mobile/Cargo.toml"
        with change(manifest, f'"{self.version}"', '"0.0.0"'):
            with self.assertRaisesRegex(ValueError, "needs bear-pdf-core"):
                release.check(ROOT)

    def test_wrong_path_to_local_dependency(self):
        manifest = "crates/bear-pdf-mobile/Cargo.toml"
        with change(manifest, "../bear-pdf-core", "../bear-pdf-keys"):
            with self.assertRaisesRegex(ValueError, "wrong local path"):
                release.check(ROOT)

    def test_lockfile_must_include_each_local_package_at_this_version(self):
        with change("Cargo.lock", 'name = "bear-pdf"', 'name = "other"'):
            with self.assertRaisesRegex(ValueError, "Cargo.lock"):
                release.check(ROOT)

    def test_renderer_must_be_the_only_pinned_local_override(self):
        overrides = [
            ("Cargo.toml", "vendor/eframe", "wrong/eframe"),
            ("vendor/eframe/Cargo.toml", 'version = "0.38.1"',
             'version = "0.38.2"'),
            ("Cargo.lock", 'name = "eframe"', 'name = "unknown"'),
            ("Cargo.lock", 'name = "eframe"',
             'name = "eframe"\nsource = "registry"'),
        ]
        for path, old, new in overrides:
            with self.subTest(path=path, new=new), change(path, old, new):
                with self.assertRaisesRegex(ValueError, "eframe"):
                    release.check_versions(ROOT, self.tag)

    def test_missing_heading_or_document(self):
        for replacement in ("#unknown", "/missing.md"):
            edit = change(release.TEMPLATE, "#install-on-desktop", replacement)
            with self.subTest(replacement=replacement), edit:
                with self.assertRaisesRegex(ValueError, "missing"):
                    release.check(ROOT)

    def test_missing_relative_link_in_readme(self):
        with change("README.md", "docs/HELP.md", "docs/UNKNOWN.md"):
            with self.assertRaisesRegex(ValueError, "UNKNOWN"):
                release.check(ROOT)

    def test_bad_download_target_and_missing_reference(self):
        changes = (
            ("@VERSION@-windows-arm64", "@VERSION@-windows-x64"),
            ("[win-arm64]:", "[extra]:"),
            ("[checksums]:", "[mac]:"),
            ("@DOWNLOAD@/SHA256SUMS", "@DOWNLOAD@/SHA256"),
            ("@VERSION@", "0.0.0"),
            ("@DOWNLOAD@/SHA256SUMS", "@TYPO@/SHA256SUMS"),
        )
        for old, new in changes:
            with self.subTest(old=old), change(release.TEMPLATE, old, new):
                with self.assertRaises(ValueError):
                    release.check(ROOT)

    def test_workflow_must_publish_all_packages_and_checksum_file(self):
        edits = (
            ("{deb,rpm,tar.gz}", "{deb,rpm}"),
            ("manifest.sh verify", "echo"),
            ("manifest.sh sign", "echo"),
            ("SHA256SUMS.sig", "unsigned"),
            ("name: windows-arm64,", "name: windows-other,"),
            ("test-windows-upgrade.ps1", "omitted.ps1"),
        )
        for old, new in edits:
            with self.subTest(old=old), change(release.WORKFLOW, old, new):
                with self.assertRaises(ValueError):
                    release.check(ROOT)

    def test_package_output_name_drift(self):
        with change("packaging/windows.sh", "$name.zip", "$name-old.zip"):
            with self.assertRaisesRegex(ValueError, "windows-x64.zip"):
                release.check(ROOT)

    def test_only_release_step_can_use_required_signing_secrets(self):
        extra = "      KEY: ${{ secrets.WINDOWS_CERTIFICATE }}\n"
        edits = (
            ("environment: release", "environment: staging"),
            ('WIN_SIGN_REQUIRED: "1"', 'WIN_SIGN_REQUIRED: "0"'),
            ("secrets.WINDOWS_CERTIFICATE ", "secrets.OTHER "),
            ("secrets.WINDOWS_CERTIFICATE_PASSWORD", "secrets.OLD_PASSWORD"),
            ("  build:\n", "  build:\n    env:\n" + extra),
        )
        for old, new in edits:
            edit = change(release.WORKFLOW, old, new)
            with self.subTest(old=old), edit, self.assertRaises(ValueError):
                release.check(ROOT)

    def test_windows_app_installer_and_uninstaller_require_signatures(self):
        edits = (
            ("sh", 'bash packaging/sign.sh "$work/'),
            ("sh", 'bash packaging/sign.sh "$output/'),
            ("sh", "-DSIGN="),
            ("nsi", "!uninstfinalize"),
        )
        for extension, old in edits:
            script = f"packaging/windows.{extension}"
            edit = change(script, old, "# omitted")
            with self.subTest(old=old), edit, self.assertRaises(ValueError):
                release.check(ROOT)

    def test_portable_readme_keeps_help_local_and_tags_other_guides(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            script = ROOT / "packaging/readme.sh"
            subprocess.run(["bash", script, self.version, folder], check=True)
            help_path = Path("docs/HELP.md")
            self.assertEqual((ROOT / help_path).read_bytes(),
                             (folder / help_path).read_bytes())
            readme = release.document(folder / "README.md")
            self.assertIn("](docs/HELP.md)", readme)
            section = f"/{self.tag}/DEVELOPMENT.md#windows-signing)"
            self.assertIn(section, readme)
            for guide in ("DEVELOPMENT.md", "docs/MOBILE.md",
                          "docs/MOBILE-PRIVACY.md"):
                link = f"{release.REPO}/blob/{self.tag}/{guide}"
                self.assertIn(link, readme)
            release.check_links(ROOT, ROOT / "README.md", readme, self.version)
            bundled = {"docs/HELP.md", "LICENSE", "assets/ocr/OCR-MODELS.md"}
            for link in re.findall(r"\]\(([^\s)]+)\)", readme):
                if not link.startswith("https://"):
                    self.assertIn(link, bundled)


class ArtifactChecks(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        version = release.check_versions(ROOT, None)
        links = release.downloads(version)
        self.file = self.folder / links["mac"]
        self.sums = self.folder / release.SUMS
        (self.folder / release.SIG).write_bytes(b"invalid")
        lines = []
        for name in sorted(set(links.values()) - {release.SUMS, release.SIG}):
            data = f"test package {name}".encode()
            (self.folder / name).write_bytes(data)
            lines.append(f"{hashlib.sha256(data).hexdigest()}  {name}\n")
        self.sums.write_text("".join(lines), encoding="utf-8")

    def test_complete_directory_and_rendered_notes(self):
        with self.assertRaisesRegex(ValueError, "Invalid release manifest"):
            release.check(ROOT, assets=self.folder)
        with patch.object(release, "verify_publisher") as verify:
            version, count = release.check(ROOT, assets=self.folder)
            verify.assert_called_once_with(ROOT, version, self.folder)
        self.assertEqual(11, count)
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "notes.md"
            base = f"{release.REPO}/releases/download/v{version}"
            text = release.document(ROOT / release.TEMPLATE)
            text = text.replace("@VERSION@", version)
            path.write_text(text.replace("@DOWNLOAD@", base), encoding="utf-8")
            release.check(ROOT, notes=path)
            path.write_text("stale notes", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Rendered release notes"):
                release.check(ROOT, notes=path)

    def test_corrupted_empty_and_missing_assets(self):
        self.file.write_bytes(b"other data")
        with self.assertRaisesRegex(ValueError, "Checksum mismatch"):
            release.check(ROOT, assets=self.folder)
        self.file.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "Empty release asset"):
            release.check(ROOT, assets=self.folder)
        self.file.unlink()
        with self.assertRaisesRegex(ValueError, "missing files"):
            release.check(ROOT, assets=self.folder)

    def test_missing_duplicate_or_invalid_checksum(self):
        lines = release.document(self.sums).splitlines(keepends=True)
        for bad in (lines[:-1], lines + lines[:1], ["invalid\n"]):
            self.sums.write_text("".join(bad), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "SHA256SUMS"):
                release.check(ROOT, assets=self.folder)


if __name__ == "__main__":
    unittest.main()
