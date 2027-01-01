"""Build signed mobile artifacts locally from exact tags. Never upload."""

import argparse
import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

if __package__:
    from . import check_mobile_android as android
    from . import mobile_trial as trial
else:
    import check_mobile_android as android
    import mobile_trial as trial

ROOT = Path(__file__).resolve().parents[1]
TAG = re.compile(r"mobile-v([0-9]+\.[0-9]+\.[0-9]+)(?:-(alpha|beta|rc)\.([1-9][0-9]*))?")
PREVIOUS = {"beta": "alpha", "rc": "beta", "stable": "rc"}
TASKS = {
    "play": ("bundleRelease", "bundle/release/BearPDF-release.aab"),
    "apk": ("assembleRelease", "apk/release/BearPDF-release.apk"),
}


def git(*args):
    return subprocess.check_output(["git", *args], text=True, cwd=ROOT).strip()


def parse_tag(tag):
    match = TAG.fullmatch(tag)
    if not match:
        raise ValueError("Expected a mobile-vX.Y.Z tag with optional alpha, beta or rc number")
    return match[1], match[2] or "stable"


def revision(tag):
    return git("rev-parse", "--verify", "refs/tags/" + tag + "^{commit}")


def check_input(tag, build, platform, record):
    version, stage = parse_tag(tag)
    if not 1 <= build <= 2_100_000_000:
        raise ValueError("Use a positive build number up to 2100000000")
    commit = revision(tag)
    if commit != git("rev-parse", "HEAD") or git("status", "--porcelain"):
        raise ValueError("Use a clean checkout of the requested mobile tag")
    if stage != "alpha":
        if not record:
            raise ValueError("Supply the previous trial record with --evidence")
        previous = record["tested_tag"]
        if parse_tag(previous) != (version, PREVIOUS[stage]):
            raise ValueError("Wrong trial stage or version")
        tested = revision(previous)
        if stage == "stable" and tested != commit:
            raise ValueError("The stable commit must match the tested release candidate")
        git("merge-base", "--is-ancestor", tested, commit)
        trial.verify(record, platform, previous, build, tested)
    return version, commit


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def package(channel, version, build):
    os.environ.update(BEAR_MOBILE_VERSION=version, BEAR_MOBILE_BUILD=str(build))
    if channel == "apple":
        if not os.getenv("BEAR_APPLE_EXPORT_OPTIONS"):
            raise ValueError("Supply an offline App Store export plist")
        run("bash", "mobile/ios/archive.sh")
        return ROOT / "mobile/ios/build/export/BearPDF.ipa"
    certificate = os.environ["BEAR_ANDROID_CERT_SHA256"]
    task, relative = TASKS[channel]
    run("bash", "mobile/android/prepare.sh")
    run("gradle", "--no-daemon", "-p", "mobile/android", task)
    file = ROOT / "mobile/android/build/outputs" / relative
    android.verify(file, version, str(build), certificate)
    return file


def retain(source, tag, commit, build, folder):
    # Never overwrite a prior APK, store upload or release receipt.
    filename = f"bear-pdf-{tag}-build{build}{source.suffix}"
    dest = folder / filename
    digest = hashlib.sha256()
    with source.open("rb") as src, dest.open("xb") as out:
        for block in iter(lambda: src.read(1024 * 1024), b""):
            out.write(block)
            digest.update(block)
    with dest.with_suffix(dest.suffix + ".sha256").open("x") as out:
        out.write(f"{digest.hexdigest()}  {filename}\n")
    print(f"Verified {filename} from {commit}. No upload performed.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("channel", choices=["play", "apk", "apple"])
    parser.add_argument("tag")
    parser.add_argument("build", type=int)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    try:
        record = None
        if args.evidence:
            record = json.loads(args.evidence.read_text(encoding="utf-8"))
        platform = "ios" if args.channel == "apple" else "android"
        version, commit = check_input(args.tag, args.build, platform, record)
        if not args.destination.is_dir() or args.destination.resolve().is_relative_to(ROOT):
            raise ValueError("Use an existing private output directory outside the checkout")
        file = package(args.channel, version, args.build)
        retain(file, args.tag, commit, args.build, args.destination)
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
