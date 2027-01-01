"""Exercise Windows release signing offline, using only a disposable PFX."""

import base64
import hashlib
import os
import shutil
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path

PACKAGING = Path(__file__).resolve().parents[2] / "packaging"
PIN = PACKAGING / "Bear-Windows.cer"
SIGN = PACKAGING / "sign.sh"
EXPECTED = "160c2f72951de003913995f9ffca72054886be70d5067376bacdc0de1d62304a"
COMPILER = "x86_64-w64-mingw32-gcc"
TOOLS = ("openssl", "osslsigncode", COMPILER)
PASSWORD = "test only $?!"
# Require the timestamp option, then omit it to keep the test offline. The
# actual signing and verification commands both use the installed tool.
OFFLINE = """#!/usr/bin/env python3
import os
import subprocess
import sys
from pathlib import Path

assert "WINDOWS_CERTIFICATE" not in os.environ
assert "WINDOWS_CERTIFICATE_PASSWORD" not in os.environ
args = sys.argv[1:]
if args[0] == "sign":
    assert "-readpass" in args and "-pass" not in args
    index = args.index("-ts")
    del args[index:index + 2]
if args[0] == "verify":
    assert "-CAfile" in args and "-require-leaf-hash" in args
subprocess.run([os.environ["SIGNER"], *args], check=True)
if args[0] == "sign" and os.environ.get("CORRUPT"):
    path = Path(args[args.index("-out") + 1])
    data = bytearray(path.read_bytes())
    data[512] ^= 1
    path.write_bytes(data)
"""


def run_sign(script, target, **values):
    # Never inherit any release credentials from the calling environment.
    env = {"PATH": os.environ["PATH"], **values}
    return subprocess.run(
        ["bash", script, target], env=env, text=True, capture_output=True,
        check=False, timeout=30,
    )


class SigningPolicy(unittest.TestCase):
    @unittest.skipUnless(shutil.which("pwsh"), "requires PowerShell 7")
    def test_provisioning_offline(self):
        script = PACKAGING / "test-signing-key.ps1"
        subprocess.run(
            ["pwsh", "-NoProfile", "-NonInteractive", "-File", script],
            check=True, timeout=60,
        )

    def test_shared_public_certificate(self):
        self.assertEqual(hashlib.sha256(PIN.read_bytes()).hexdigest(), EXPECTED)

    def test_unsigned_only_for_local_builds_with_neither_secret(self):
        with tempfile.TemporaryDirectory() as temp:
            target = Path(temp) / "example.exe"
            target.write_bytes(b"unchanged")
            unsigned = run_sign(SIGN, target)
            self.assertEqual(unsigned.returncode, 0, unsigned.stderr)
            self.assertEqual(target.read_bytes(), b"unchanged")
            for values in (
                {"WIN_SIGN_REQUIRED": "1"},
                {"WINDOWS_CERTIFICATE": "bad"},
                {"WINDOWS_CERTIFICATE_PASSWORD": PASSWORD},
                {"WINDOWS_CERTIFICATE": "invalid!",
                 "WINDOWS_CERTIFICATE_PASSWORD": PASSWORD},
            ):
                with self.subTest(keys=tuple(values)):
                    result = run_sign(SIGN, target, **values)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertNotIn(PASSWORD, result.stderr + result.stdout)
                    self.assertEqual(target.read_bytes(), b"unchanged")


def generate_fixture(folder):
    def command(*args, data=""):
        subprocess.run(
            args, check=True, cwd=folder, text=True, input=data,
            capture_output=True, env={"PATH": os.environ["PATH"]},
        )

    command(COMPILER, "-x", "c", "-", "-o", "test.exe",
            data="int main(void) { return 0; }\n")
    command("openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
            "-days", "1", "-subj", "/CN=Offline signing test",
            "-addext", "extendedKeyUsage=codeSigning",
            "-addext", "keyUsage=digitalSignature",
            "-out", "test.pem", "-keyout", "key.pem")
    command("openssl", "pkcs12", "-export", "-inkey", "key.pem",
            "-in", "test.pem", "-out", "test.pfx",
            "-passout", "stdin", data=PASSWORD + "\n")
    command("openssl", "x509", "-in", "test.pem", "-outform", "DER",
            "-out", PIN.name)


@unittest.skipUnless(all(map(shutil.which, TOOLS)),
                     "requires OpenSSL, osslsigncode and MinGW-w64")
class SigningIntegration(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.folder = Path(temp.name)
        generate_fixture(cls.folder)
        cls.script = cls.folder / SIGN.name
        shutil.copyfile(SIGN, cls.script)
        wrapper = cls.folder / "osslsigncode"
        wrapper.write_text(OFFLINE, encoding="utf-8")
        wrapper.chmod(0o700)

    def setUp(self):
        self.target = self.folder / "unsigned program.exe"
        self.original = (self.folder / "test.exe").read_bytes()
        self.target.write_bytes(self.original)
        pfx = (self.folder / "test.pfx").read_bytes()
        self.values = {
            "WIN_SIGN_REQUIRED": "1",
            "WINDOWS_CERTIFICATE": base64.b64encode(pfx).decode("ascii"),
            "WINDOWS_CERTIFICATE_PASSWORD": PASSWORD,
            "SIGNER": shutil.which("osslsigncode"),
            "PATH": str(self.folder) + os.pathsep + os.environ["PATH"],
        }

    def test_valid_pfx_produces_verifiable_signature(self):
        result = run_sign(self.script, self.target, **self.values)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotEqual(self.original, self.target.read_bytes())
        self.assert_verified(self.target)

    def assert_verified(self, target):
        subprocess.run(
            ["osslsigncode", "verify", "-CAfile", self.folder / "test.pem",
             "-in", target], check=True, capture_output=True,
            env={"PATH": os.environ["PATH"]},
        )

    def assert_rejected(self, script):
        result = run_sign(script, self.target, **self.values)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.original, self.target.read_bytes())
        for name in ("WINDOWS_CERTIFICATE", "WINDOWS_CERTIFICATE_PASSWORD"):
            self.assertNotIn(self.values[name], result.stderr + result.stdout)

    def test_wrong_certificate(self):
        self.assert_rejected(SIGN)

    def test_wrong_password(self):
        self.values["WINDOWS_CERTIFICATE_PASSWORD"] = "incorrect"
        self.assert_rejected(self.script)

    def test_damaged_signature_does_not_replace_input(self):
        self.values["CORRUPT"] = "1"
        self.assert_rejected(self.script)

    @unittest.skipUnless(shutil.which("makensis") and shutil.which("zip"),
                         "requires NSIS and zip")
    def test_windows_packages(self):
        # Both packaging paths use the same small PE. Nothing is executed.
        package = self.folder / "packaging"
        package.mkdir()
        for name in ("sign.sh", "readme.sh", "windows.sh", "windows.nsi",
                     "bear-pdf.ico", "setup.bmp"):
            shutil.copyfile(PACKAGING / name, package / name)
        shutil.copyfile(self.folder / PIN.name, package / PIN.name)
        for name in ("README.md", "LICENSE", "integration", "docs", "assets"):
            (self.folder / name).symlink_to(PACKAGING.parent / name)
        if "NSISDIR" in os.environ:
            self.values["NSISDIR"] = os.environ["NSISDIR"]
        for arch in ("x64", "arm64"):
            with self.subTest(arch=arch):
                self.check_packages(package / "windows.sh", arch)

    def check_packages(self, script, arch):
        result = subprocess.run(
            ["bash", script, "1.2.3", self.target, arch, self.folder],
            env=self.values, cwd=self.folder, capture_output=True,
            text=True, timeout=60, check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        # App, NSIS uninstaller and finished setup must each pass verification.
        lines = result.stdout.splitlines()
        self.assertEqual(3, sum(line.startswith("Signed ") for line in lines))
        base = f"bear-pdf-1.2.3-windows-{arch}"
        self.assert_verified(self.folder / f"{base}-setup.exe")
        with zipfile.ZipFile(self.folder / f"{base}.zip") as archive:
            portable = archive.extract(f"{base}/bear-pdf.exe", self.folder)
        self.assert_verified(portable)


class UpgradeChecks(unittest.TestCase):
    integration = PACKAGING.parent / "integration"

    def test_stage_verify_then_commit(self):
        source = (PACKAGING / "windows.nsi").read_text()
        body = source.split('Section "Install"', 1)[1].split("SectionEnd")[0]
        steps = [
            "Call Recover",
            'SetOutPath "$stage"',
            'WriteUninstaller "$stage\\uninstall.exe"',
            "Call CheckProgram",
            "!insertmacro Payload Backup",
            'FileOpen $0 "$stage\\pending" w',
            "!insertmacro Payload Replace",
            'Delete "$stage\\pending"',
            "CreateShortcut",
            "Exec ",
        ]
        offsets = [body.index(step) for step in steps]
        self.assertEqual(offsets, sorted(offsets))
        self.assertNotIn("DeleteProgram", body)
        self.assertNotIn('Delete "$INSTDIR', body)
        self.assertIn("!insertmacro Payload Restore", source)
        self.assertIn("kernel32::MoveFileExW", source)
        self.assertIn('StrCmp $5 "${BINARY_SHA256}"', source)
        script = (PACKAGING / "windows.sh").read_text()
        self.assertLess(script.index("bash packaging/sign.sh"),
                        script.index("digest=$(sha256sum"))
        self.assertIn('"-DBINARY_SHA256=$digest"', script)

    def test_native_upgrade_gates(self):
        workflow = PACKAGING.parent / ".github/workflows/release.yml"
        release = workflow.read_text().split("\n  publish:")[0]
        self.assertIn("integration/test-windows-upgrade.ps1", release)
        self.assertIn("integration/test-linux-upgrade.sh", release)
        self.assertIn("install_bundle out/*.dmg", release)
        self.assertIn("windows-11-arm", release)
        upgrade = (self.integration / "test-windows-upgrade.ps1").read_text()
        for required in (
            "Test-Rollback", "Assert-Preserved", "'/S /UPDATE'",
            "Assert-Signed $setup", "Assert-Signed $exe",
            "Assert-Signed $remove", "TimeStamperCertificate",
            "GetCertHashString", "Get-PortableHash", "Win32_ProcessStartTrace",
            "Uninstall-App", "$digests[$Arch]",
            "Get-FileHash -LiteralPath $settings, $draft, $sidecar",
        ):
            self.assertIn(required, upgrade)

    @unittest.skipUnless(shutil.which("pwsh"), "requires PowerShell")
    def test_upgrade_refuses_non_disposable_hosts(self):
        result = subprocess.run(
            ["pwsh", "-NoProfile", "-File",
             self.integration / "test-windows-upgrade.ps1",
             "-Arch", "x64", "-Version", "1.0.0"],
            text=True, capture_output=True, timeout=30, check=False,
            env=dict(os.environ, RUNNER_ENVIRONMENT="self-hosted"),
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("hosted Windows runner", result.stderr)

    def test_modified_native_fixtures_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            fake = Path(folder) / "curl"
            fake.write_text(
                "#!/bin/sh\n"
                'while test "$1" != -o; do shift; done\n'
                'echo "modified" > "$2"\n'
            )
            fake.chmod(0o755)
            env = dict(os.environ, PATH=f"{folder}:{os.environ['PATH']}")
            for platform in ("linux-x64", "linux-arm64", "macos"):
                result = subprocess.run(
                    ["bash", self.integration / "previous-release.sh",
                     platform, folder], env=env, text=True, check=False,
                    capture_output=True, timeout=10,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("Unexpected SHA-256", result.stderr)
                self.assertFalse((Path(folder) / "version").exists())


if __name__ == "__main__":
    unittest.main()
