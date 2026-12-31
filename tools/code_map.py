"""Writes the file list of docs/CODE-MAP.md from each source file's own first sentence.

Run with --check to fail instead of writing when the list is out of date.
"""

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MAP = ROOT / "docs" / "CODE-MAP.md"
MARK = "<!-- files: written by tools/code_map.py -->"


def description(path):
    """The first line of the comment at the top of a file, or None."""
    first = path.read_text(encoding="utf-8").lstrip().split("\n", 1)[0]
    for start in ("//!", '"""'):
        if first.startswith(start):
            return first[len(start):].strip().rstrip('"')
    return None


def listing():
    rows = ["| File | What it is |", "|---|---|"]
    missing = []
    files = sorted([*ROOT.glob("crates/**/*.rs"), *ROOT.glob("tools/*.py")])
    for path in files:
        name = path.relative_to(ROOT).as_posix()
        text = description(path)
        if text is None:
            missing.append(name)
        rows.append(f"| `{name}` | {text} |")
    if missing:
        sys.exit("No description at the top of: " + ", ".join(missing))
    return "\n".join(rows) + "\n"


def main():
    old = MAP.read_text(encoding="utf-8")
    new = old.split(MARK)[0] + MARK + "\n\n" + listing()
    if "--check" in sys.argv:
        if old != new:
            sys.exit("docs/CODE-MAP.md is out of date: run python tools/code_map.py")
    else:
        MAP.write_text(new, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
