"""Collect private, build-specific mobile test evidence before promotion."""

import argparse
import json
import re
from datetime import date
from pathlib import Path

DEVICES = {
    "android": ["low_memory_phone", "current_phone", "tablet"],
    "ios": ["older_iphone", "current_iphone", "ipad"],
}
CHECKS = [
    "install_upgrade_draft", "native_tests", "open_with", "cloud_offline",
    "save_reopen_original", "interrupted_transfer", "worker_recovery",
    "memory_zoom_scans", "layout_themes", "screen_reader_large_type",
    "keyboard_touch", "extended_session",
]
REVIEWS = ["privacy", "license_rights", "store_disclosures", "signing",
           "source_available", "local_suites", "desktop_appearance"]
BLOCKERS = ["data_loss", "crashes", "hangs", "other_blockers"]


def template(platform, tag, commit, build):
    def device():
        return {"model": "", "os": "", "evidence": "",
                "results": dict.fromkeys(CHECKS)}

    return {
        "platform": platform, "tested_tag": tag, "commit": commit,
        "build": build, "reviewer": "", "reviews": dict.fromkeys(REVIEWS),
        "devices": {name: device() for name in DEVICES[platform]},
        "open_issues": dict.fromkeys(BLOCKERS),
        "beta": {"start": "", "end": "", "feedback_review": ""},
    }


def require(ok, name):
    if not ok:
        raise ValueError("Missing or invalid evidence for " + name)


def filled(value):
    return isinstance(value, str) and bool(value.strip())


def verify_devices(record, platform):
    for name in DEVICES[platform]:
        device = record["devices"][name]
        for field in ("model", "os", "evidence"):
            require(filled(device.get(field)), name + "/" + field)
        for test in CHECKS:
            require(device["results"].get(test) is True, name + "/" + test)
    if platform == "android":
        require(record.get("page_sizes_kib") == [4, 16], "installed splits")


def verify_beta(beta, platform, today):
    start, end = (date.fromisoformat(beta[key]) for key in ("start", "end"))
    require(end <= today and (end - start).days >= 14, "14-day beta")
    require(filled(beta["feedback_review"]), "beta feedback review")
    if platform == "android":
        applies = beta.get("play_closed_test_required")
        require(type(applies) is bool, "Play account requirement")
        if applies:
            count = beta.get("continuous_testers")
            require(type(count) is int and count >= 12, "continuous testers")


def verify(record, platform, previous, build, commit, today=None):
    require(record["platform"] == platform, "platform")
    require(record["tested_tag"] == previous, "previous tag")
    require(record["commit"] == commit, "tested commit")
    old = record["build"]
    require(type(old) is int and 0 < old < build, "increasing build")
    require(filled(record["reviewer"]), "reviewer")
    for review in REVIEWS:
        require(record["reviews"].get(review) is True, review)
    for kind in BLOCKERS:
        count = record["open_issues"].get(kind)
        require(type(count) is int and count == 0, kind)
    verify_devices(record, platform)
    if "-beta." in previous or "-rc." in previous:
        verify_beta(record["beta"], platform, today or date.today())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=DEVICES)
    parser.add_argument("tag")
    parser.add_argument("commit")
    parser.add_argument("build", type=int)
    parser.add_argument("file", type=Path)
    args = parser.parse_args()
    if not re.fullmatch("[0-9a-f]{40}", args.commit) or args.build < 1:
        parser.error("Use the full source commit and positive build number")
    record = template(args.platform, args.tag, args.commit, args.build)
    if args.platform == "android":
        record["page_sizes_kib"] = []
        record["beta"].update(play_closed_test_required=None, continuous_testers=None)
    with args.file.open("x", encoding="utf-8") as stream:
        json.dump(record, stream, indent=2)
        stream.write("\n")


if __name__ == "__main__":
    main()
