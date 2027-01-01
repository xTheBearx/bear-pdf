"""Compare the desktop paint output with the last pre-mobile revision.

Run python3 integration/desktop_appearance.py in a full Git checkout.
Use --reference PATH to supply a separate trusted checkout of that version.
The test compiles temporary copies only. It never edits desktop sources.
"""

import argparse
import io
import os
import shutil
import subprocess
import tarfile
import tempfile
from pathlib import Path
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
BASE = "458d1d772b3f71a9bd6b42ee79f2ba0b55a97495"  # Desktop after PR 22
FILES = (
    ".cargo", "Cargo.toml", "Cargo.lock", "crates", "packaging", "docs",
    "assets", "integration/sample.pdf",
)
PROBE = ROOT / "integration" / "desktop" / "paint.rs"


def prepare(source, workspace):
    if source is None:
        data = subprocess.check_output(
            ["git", "archive", BASE, "--", *FILES], cwd=ROOT
        )
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            archive.extractall(workspace, filter="data")
    else:
        for name in FILES:
            item = source / name
            target = workspace / name
            target.parent.mkdir(parents=True, exist_ok=True)
            if item.is_dir():
                shutil.copytree(item, target)
            else:
                shutil.copyfile(item, target)
    app = workspace / "crates" / "bear-pdf" / "src"
    shutil.copyfile(PROBE, app / "desktop_paint.rs")
    with (app / "main.rs").open("a", encoding="utf-8") as main:
        main.write("\n#[cfg(test)]\nmod desktop_paint;\n")


def render(source, workspace):
    prepare(source, workspace)
    stamp = uuid4().hex
    target = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    env = dict(os.environ, BEAR_PAINT_RUN=stamp, CARGO_TARGET_DIR=str(target))
    output = subprocess.check_output(
        [
            "cargo", "test", "--locked", "-p", "bear-pdf", "--bin",
            "bear-pdf", "desktop_paint::compare_desktop_appearance",
            "--", "--exact", "--nocapture",
        ],
        cwd=workspace,
        env=env,
        text=True,
    )
    frames = {}
    for line in output.splitlines():
        if line.startswith(f"PAINT {stamp} "):
            _, _, scene, digest = line.split()
            frames[scene] = digest
    if len(frames) != 48:
        raise SystemExit(f"Expected 48 fresh scenes, got {len(frames)}")
    return frames


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        before = render(args.reference, Path(folder) / "before")
        after = render(ROOT, Path(folder) / "after")
    changed = [key for key in before if before[key] != after.get(key)]
    if changed:
        raise SystemExit("Desktop painting changed in\n" + "\n".join(changed))
    print(f"All {len(after)} desktop paint comparisons passed")


if __name__ == "__main__":
    main()
