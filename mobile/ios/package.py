"""Validate iOS build settings and inspect the actual device archive."""

import argparse
import os
import plistlib
import re
import tomllib
from pathlib import Path

IOS = Path(__file__).resolve().parent
BUNDLE = "io.github.xthebearx.bear-pdf.mobile"


def versions(env):
    """Use the workspace version only for a local developer build."""
    manifest = IOS.parents[1] / "Cargo.toml"
    workspace = tomllib.loads(manifest.read_text())["workspace"]["package"]
    version = env.get("BEAR_MOBILE_VERSION", workspace["version"])
    build = env.get("BEAR_MOBILE_BUILD", "1")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("BEAR_MOBILE_VERSION must be three decimal numbers")
    if not re.fullmatch(r"[1-9][0-9]*", build):
        raise ValueError("BEAR_MOBILE_BUILD must be a positive integer")
    return version, build


def check_app(app, version, build):
    """Compare the installed identity and offline assets with the inputs."""
    info = plistlib.loads((app / "Info.plist").read_bytes())
    expected = {
        "CFBundleIdentifier": BUNDLE,
        "CFBundleShortVersionString": version,
        "CFBundleVersion": build,
        "DTPlatformName": "iphoneos",
        "LSSupportsOpeningDocumentsInPlace": True,
    }
    for key, value in expected.items():
        if info.get(key) != value:
            raise ValueError(f"Unexpected {key} in the signed app")
    if sorted(info.get("UIDeviceFamily", [])) != [1, 2]:
        raise ValueError("Expected iPhone and iPad support")
    if int(info.get("DTPlatformVersion", "0").split(".")[0]) < 26:
        raise ValueError("Use the iOS 26 SDK or later")
    check_assets(app, version)


def check_assets(app, version):
    """Read packaged plists whether Xcode emitted binary or XML format."""
    privacy = plistlib.loads((app / "PrivacyInfo.xcprivacy").read_bytes())
    if privacy != plistlib.loads((IOS / "PrivacyInfo.xcprivacy").read_bytes()):
        raise ValueError("The app privacy manifest differs from the source")
    assets = IOS.parent / "web"
    for src in assets.rglob("*"):
        if src.is_file() and not src.name.startswith("."):
            packaged = app / "web" / src.relative_to(assets)
            if packaged.read_bytes() != src.read_bytes():
                raise ValueError(f"Unexpected content for {src.name}")
    css = (app / "web" / "tokens.css").read_text()
    if f"--version: {version};" not in css:
        raise ValueError("The offline Help version does not match the app")


def check_options(path):
    """Accept only an offline App Store export with an explicit build."""
    if not path.is_absolute():
        raise ValueError("Set BEAR_APPLE_EXPORT_OPTIONS to an absolute path")
    settings = plistlib.loads(path.read_bytes())
    if settings.get("destination", "export") != "export":
        raise ValueError("The export options must use destination export")
    if settings.get("method") != "app-store-connect":
        raise ValueError("Use the app-store-connect export method")
    if settings.get("manageAppVersionAndBuildNumber") is not False:
        raise ValueError("Set manageAppVersionAndBuildNumber to false")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    operations = parser.add_subparsers(required=True, dest="operation")
    operations.add_parser("version")
    operations.add_parser("verify").add_argument("app", type=Path)
    operations.add_parser("options").add_argument("plist", type=Path)
    args = parser.parse_args()
    try:
        version, build = versions(os.environ)
        if args.operation == "verify":
            check_app(args.app, version, build)
        elif args.operation == "options":
            check_options(args.plist)
        else:
            (IOS / "Version.xcconfig").write_text(
                f"MARKETING_VERSION = {version}\n"
                f"CURRENT_PROJECT_VERSION = {build}\n"
            )
    except (ValueError, OSError, plistlib.InvalidFileException) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
