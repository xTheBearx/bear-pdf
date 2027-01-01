"""Verify the signed APK or Play upload from a local, tagged mobile build."""

import argparse
import os
import re
import struct
import subprocess
import xml.etree.ElementTree as xml
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = "org.beardesign.pdf"
ANDROID = "{http://schemas.android.com/apk/res/android}"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def output(*command):
    return subprocess.check_output(command, text=True, env={
        **os.environ, "LC_ALL": "C", "LANG": "C"
    })


def check_elf(data):
    require(data[:6] == b"\x7fELF\x02\x01", "Expected a 64-bit ELF")
    machine, = struct.unpack_from("<H", data, 18)
    require(machine == 183, "Expected arm64")
    table, = struct.unpack_from("<Q", data, 32)
    stride, count = struct.unpack_from("<HH", data, 54)
    loads = 0
    for i in range(count):
        entry = struct.unpack_from("<II6Q", data, table + i * stride)
        if entry[0] == 1:
            loads += 1
            require(entry[7] >= 16384, "Misaligned ELF segment")
            require((entry[2] - entry[3]) % 16384 == 0, "Invalid ELF offset")
    require(loads > 0, "Missing ELF load segments")


def check_assets(package, prefix):
    web = ROOT / "mobile/web"
    files = package.namelist()
    require(len(set(files)) == len(files), "Duplicate archive entries")
    for asset in web.rglob("*"):
        if asset.is_file() and not asset.name.startswith("."):
            name = prefix + "assets/" + asset.relative_to(web).as_posix()
            require(package.read(name) == asset.read_bytes(), f"Stale {name}")
    library = prefix + "lib/arm64-v8a/libbear_pdf_mobile.so"
    require([x for x in files if x.endswith(".so")] == [library],
            "Unexpected native libraries")
    check_elf(package.read(library))


def check_apk(file, version, build):
    output("zipalign", "-c", "-P", "16", "4", file)
    cert = output("apksigner", "verify", "--print-certs", file)
    info = output("aapt2", "dump", "badging", file)
    for value in [f"name='{PACKAGE}'", f"versionName='{version}'",
                  f"versionCode='{build}'", "targetSdkVersion:'36'",
                  "minSdkVersion:'30'", "native-code: 'arm64-v8a'"]:
        require(value in info, f"Invalid APK metadata, expected {value}")
    require("uses-permission" not in info, "Unexpected app permission")
    require("application-debuggable" not in info, "Debuggable APK")
    return cert, re.findall(r"certificate SHA-256 digest: (\w+)", cert)


def check_bundle(file, version, build):
    tool = ["java", "-jar", os.environ["BUNDLETOOL_JAR"]]
    bundle = f"--bundle={file}"
    output(*tool, "validate", bundle)
    config = output(*tool, "dump", "config", bundle)
    require("PAGE_ALIGNMENT_16K" in config, "Check AAB page alignment")
    root = xml.fromstring(output(*tool, "dump", "manifest", bundle))
    require(root.get("package") == PACKAGE, "Wrong Android ID")
    for name, value in [("versionName", version), ("versionCode", build)]:
        require(root.get(ANDROID + name) == value, f"Wrong {name}")
    sdk = root.find("uses-sdk")
    require(sdk is not None and sdk.get(ANDROID + "minSdkVersion") == "30"
            and sdk.get(ANDROID + "targetSdkVersion") == "36", "Wrong SDK")
    require(not any(n.tag.startswith("uses-permission") for n in root),
            "Unexpected app permission")
    require(root.find("application").get(ANDROID + "debuggable") != "true",
            "Debuggable bundle")
    report = output("jarsigner", "-J-Duser.language=en", "-verify", file)
    require("jar verified." in report and "unsigned entries" not in report,
            "Bundle signature verification failed")
    cert = output("keytool", "-J-Duser.language=en", "-printcert",
                  "-jarfile", file)
    return cert, re.findall(r"SHA256: ([a-fA-F0-9:]+)", cert)


def identity(certificate, fingerprints, expected):
    def clean(value):
        return value.replace(":", "").lower()

    require("android debug" not in certificate.lower(), "Debug certificate")
    require(re.fullmatch("[0-9a-f]{64}", clean(expected)), "Bad certificate ID")
    require(len(fingerprints) == 1 and clean(fingerprints[0]) == clean(expected),
            "Unexpected signing certificate")


def verify(file, version, build, fingerprint):
    require(file.suffix in {".apk", ".aab"}, "Expected APK or AAB")
    bundle = file.suffix == ".aab"
    with zipfile.ZipFile(file) as package:
        check_assets(package, "base/" if bundle else "")
    inspect = check_bundle if bundle else check_apk
    identity(*inspect(file, version, build), fingerprint)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    args = parser.parse_args()
    verify(args.package, os.environ["BEAR_MOBILE_VERSION"],
           os.environ["BEAR_MOBILE_BUILD"], os.environ["BEAR_ANDROID_CERT_SHA256"])
    print(f"Verified {args.package.name}")
