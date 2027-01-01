"""Keep store promotion separate from engineering and desktop releases."""

import struct
import tempfile
import unittest
from datetime import date
from pathlib import Path
from unittest.mock import patch

from tools import check_mobile_android as android
from tools import mobile_release as release
from tools import mobile_trial as trial

COMMIT = "c" * 40
BETA = "mobile-v0.2.0-beta.1"
RC = "mobile-v0.2.0-rc.1"
STABLE = "mobile-v0.2.0"


def evidence(platform="android", tag=BETA):
    record = trial.template(platform, tag, COMMIT, 10)
    record["reviewer"] = "test"
    record["reviews"] = dict.fromkeys(trial.REVIEWS, True)
    record["open_issues"] = dict.fromkeys(trial.BLOCKERS, 0)
    for device in record["devices"].values():
        device.update(model="test", os="test", evidence="test",
                      results=dict.fromkeys(trial.CHECKS, True))
    record["page_sizes_kib"] = [4, 16]
    record["beta"].update(start="2026-10-01", end="2026-10-15",
                          feedback_review="test", continuous_testers=12,
                          play_closed_test_required=True)
    return record


class Trial(unittest.TestCase):
    def validate(self, record):
        trial.verify(record, "android", BETA, 11, COMMIT, date(2026, 10, 15))

    def test_complete_android_and_ios(self):
        self.validate(evidence())
        apple = evidence("ios")
        del apple["beta"]["play_closed_test_required"]
        trial.verify(apple, "ios", BETA, 11, COMMIT, date(2026, 10, 15))

    def test_device_runs_are_required_for_each_class_and_scenario(self):
        for name in trial.DEVICES["android"]:
            for check in trial.CHECKS:
                data = evidence()
                data["devices"][name]["results"][check] = "pending"
                with self.assertRaisesRegex(ValueError, check):
                    self.validate(data)

    def test_reject_missing_reviews_and_known_blockers(self):
        for collection, names in [("reviews", trial.REVIEWS),
                                  ("open_issues", trial.BLOCKERS)]:
            for item in names:
                data = evidence()
                data[collection][item] = False if collection == "reviews" else 1
                with self.assertRaisesRegex(ValueError, item):
                    self.validate(data)

    def test_beta_duration_account_and_feedback(self):
        for key, value in [("start", "2026-10-02"), ("end", "2026-10-16"),
                           ("continuous_testers", 11), ("feedback_review", "")]:
            data = evidence()
            data["beta"][key] = value
            with self.assertRaises(ValueError):
                self.validate(data)
        data = evidence()
        data["beta"].update(play_closed_test_required=False, continuous_testers=None)
        self.validate(data)

    def test_wrong_build_tag_commit_or_platform(self):
        for key, value in [("build", 11), ("tested_tag", STABLE),
                           ("commit", "a" * 40), ("platform", "ios"),
                           ("page_sizes_kib", [4])]:
            with self.assertRaises(ValueError):
                self.validate({**evidence(), key: value})


def clean_git(*args):
    return COMMIT if args[0] == "rev-parse" else ""


class Packaging(unittest.TestCase):
    def test_reject_desktop_and_ambiguous_tags(self):
        for tag in ["v0.2.0", BETA + "-1", STABLE + "-rc", "mobile-v1.2"]:
            with self.assertRaises(ValueError):
                release.parse_tag(tag)

    @patch.object(release, "git", clean_git)
    def test_no_skipping_stages_or_unsigned_promotion(self):
        alpha = "mobile-v0.2.0-alpha.1"
        for tag, previous in [(alpha, None), (BETA, alpha), (RC, BETA), (STABLE, RC)]:
            record = evidence(tag=previous) if previous else None
            self.assertEqual(("0.2.0", COMMIT),
                             release.check_input(tag, 11, "android", record))
        for record in [None, evidence(tag=alpha), evidence(tag=BETA)]:
            with self.assertRaises(ValueError):
                release.check_input(STABLE, 11, "android", record)

    @patch.object(release, "git", clean_git)
    @patch.object(release, "revision", side_effect=[COMMIT, "d" * 40])
    def test_stable_cannot_promote_changed_code(self, _revision):
        with self.assertRaisesRegex(ValueError, "stable commit"):
            release.check_input(STABLE, 11, "android", evidence(tag=RC))

    def test_certificate_pin_must_match_and_debug_is_rejected(self):
        sha = "ab" * 32
        android.identity("local", [sha], ":".join(["AB"] * 32))
        for name, certs in [("Android Debug", [sha]), ("other", ["cd" * 32]),
                            ("multi", [sha, sha]), ("missing", [])]:
            with self.assertRaises(ValueError):
                android.identity(name, certs, sha)

    def test_android_native_alignment(self):
        data = bytearray(120)
        data[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", data, 18, 183)
        struct.pack_into("<Q", data, 32, 64)
        struct.pack_into("<HH", data, 54, 56, 1)
        struct.pack_into("<II6Q", data, 64, 1, 0, 0, 0, 0, 0, 0, 16384)
        android.check_elf(data)
        struct.pack_into("<Q", data, 112, 4096)
        with self.assertRaisesRegex(ValueError, "Misaligned"):
            android.check_elf(data)

    def test_private_output_never_replaced(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            apk = path / "candidate.apk"
            apk.write_bytes(b"first")
            release.retain(apk, BETA, COMMIT, 10, path)
            apk.write_bytes(b"second")
            with self.assertRaises(FileExistsError):
                release.retain(apk, BETA, COMMIT, 10, path)
            self.assertEqual(next(path.glob("bear-*.apk")).read_bytes(), b"first")
            self.assertTrue(next(path.glob("*.sha256")).read_text().endswith(".apk\n"))
