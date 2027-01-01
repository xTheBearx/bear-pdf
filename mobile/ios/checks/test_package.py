"""Exercise the iOS package checks on any build host, without Apple keys."""

import importlib.util
import plistlib
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

IOS = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("ios_package", IOS / "package.py")
package = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(package)


class PackageTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_version_independent_of_desktop(self):
        env = {"BEAR_MOBILE_VERSION": "0.2.0", "BEAR_MOBILE_BUILD": "1052"}
        self.assertEqual(package.versions(env), ("0.2.0", "1052"))
        for version in ["beta", "0.1", "2.0.0-rc.2", "3.2.1\nFOO=bad"]:
            with self.assertRaises(ValueError):
                package.versions({"BEAR_MOBILE_VERSION": version})
        for build in ["0", "001", "-1", "1+1", "12\n"]:
            with self.assertRaises(ValueError):
                package.versions({"BEAR_MOBILE_BUILD": build})

    def test_export_is_local_and_keeps_version(self):
        settings = {
            "method": "app-store-connect",
            "destination": "export",
            "manageAppVersionAndBuildNumber": False,
        }
        path = self.root / "ExportOptions.plist"
        path.write_bytes(plistlib.dumps(settings))
        package.check_options(path)
        for bad in [
            {"destination": "upload"},
            {"method": "development"},
            {"manageAppVersionAndBuildNumber": True},
        ]:
            path.write_bytes(plistlib.dumps(settings | bad))
            with self.assertRaises(ValueError):
                package.check_options(path)

    def test_archive_refuses_existing_output(self):
        script = shutil.copy(IOS / "archive.sh", self.root)
        previous = self.root / "build/BearPDF.xcarchive"
        previous.mkdir(parents=True)
        marker = previous / "keep"
        marker.write_text("previous")
        result = subprocess.run(
            ["bash", script], check=False, capture_output=True, text=True,
            env={"BEAR_MOBILE_VERSION": "0.2.0", "BEAR_MOBILE_BUILD": "1052",
                 "BEAR_APPLE_TEAM_ID": "ABCDE12345"},
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("safe location", result.stderr)
        self.assertEqual(marker.read_text(), "previous")

    def test_bundle_contains_pdf_handler_and_required_reasons(self):
        info = plistlib.loads((IOS / "Info.plist").read_bytes())
        self.assertTrue(info["LSSupportsOpeningDocumentsInPlace"])
        self.assertFalse(info.get("UIFileSharingEnabled"))
        handler, = info["CFBundleDocumentTypes"]
        self.assertEqual(handler["LSItemContentTypes"], ["com.adobe.pdf"])
        self.assertEqual(handler["CFBundleTypeRole"], "Viewer")
        privacy = plistlib.loads((IOS / "PrivacyInfo.xcprivacy").read_bytes())
        self.assertFalse(privacy["NSPrivacyTracking"])
        self.assertEqual(privacy["NSPrivacyCollectedDataTypes"], [])
        reasons = {
            api["NSPrivacyAccessedAPIType"]:
                api["NSPrivacyAccessedAPITypeReasons"]
            for api in privacy["NSPrivacyAccessedAPITypes"]
        }
        prefix = "NSPrivacyAccessedAPICategory"
        file_reasons = reasons[prefix + "FileTimestamp"]
        self.assertEqual(file_reasons, ["C617.1", "3B52.1"])
        self.assertEqual(reasons[prefix + "SystemBootTime"], ["35F9.1"])

    def package_fixture(self):
        app = self.root / "BearPDF.app"
        app.mkdir()
        ios = self.root / "ios"
        ios.mkdir()
        privacy = ios / "PrivacyInfo.xcprivacy"
        shutil.copy(IOS / privacy.name, privacy)
        shutil.copy(privacy, app)
        web = self.root / "web"
        web.mkdir()
        (web / "tokens.css").write_text("--version: 0.2.0;")
        shutil.copytree(web, app / "web")
        fields = {
            "CFBundleIdentifier": package.BUNDLE, "DTPlatformName": "iphoneos",
            "CFBundleShortVersionString": "0.2.0", "CFBundleVersion": "1052",
            "DTPlatformVersion": "26.0", "UIDeviceFamily": [1, 2],
            "LSSupportsOpeningDocumentsInPlace": True,
        }
        info = app / "Info.plist"
        info.write_bytes(plistlib.dumps(fields))
        return ios, app, fields

    def test_rejects_wrong_version_sdk_manifest_and_assets(self):
        ios, app, fields = self.package_fixture()
        info = app / "Info.plist"
        privacy = ios / "PrivacyInfo.xcprivacy"
        with patch.object(package, "IOS", ios):
            package.check_app(app, "0.2.0", "1052")
            for bad in [
                {"CFBundleVersion": "1053"}, {"DTPlatformVersion": "18.5"},
                {"UIDeviceFamily": [1]},
                {"CFBundleShortVersionString": "0.1.5"},
            ]:
                info.write_bytes(plistlib.dumps(fields | bad))
                with self.assertRaises(ValueError):
                    package.check_app(app, "0.2.0", "1052")
            info.write_bytes(plistlib.dumps(fields))
            (app / privacy.name).write_bytes(plistlib.dumps({}))
            with self.assertRaises(ValueError):
                package.check_app(app, "0.2.0", "1052")
            shutil.copy(privacy, app)
            (app / "web/tokens.css").write_text("--version: 0.1.5;")
            with self.assertRaises(ValueError):
                package.check_app(app, "0.2.0", "1052")
