"""Package offline licenses from Bear PDF and its locked mobile crates."""

import json
import re
import subprocess
from pathlib import Path

REPO = "https://github.com/xTheBearx/bear-pdf"
TARGETS = ("aarch64-linux-android", "aarch64-apple-ios")
FIRST_PARTY = {"bear-pdf-mobile", "bear-pdf-core"}
FONTS = {
    "Inter": "Inter-LICENSE.txt",
    "JetBrains Mono": "JetBrainsMono-OFL.txt",
}
LICENSES = ("LICENSE", "LICENCE", "COPYING", "UNLICENSE", "OFL")
LABELS = (*LICENSES, "COPYRIGHT", "NOTICE", "AUTHORS")
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"

# These published crates declare an Apache option but ship no license
# file. Use a complete copy of that standard text from the locked tree.
# Re-evaluate this list when the dependency versions or terms change.
APACHE = {
    ("asn1-rs-impl", "0.2.0"),
    ("jni", "0.22.5"),
    ("jni-macros", "0.22.5"),
    ("jni-sys-macros", "0.4.1"),
    ("p12-keystore", "0.4.4"),
}


def cargo(root, action, *args):
    command = ["cargo", action, "--locked", "--offline", *args]
    try:
        return subprocess.check_output(command, cwd=root, encoding="utf-8")
    except subprocess.CalledProcessError as error:
        raise RuntimeError(
            "Cannot resolve the locked mobile packages offline. "
            "Run cargo fetch --locked before preparing mobile assets."
        ) from error


def target_packages(root, target):
    """Select normal dependencies only, with their mobile features."""
    query = ("--format-version=1", "--filter-platform", target)
    raw = cargo(root, "metadata", *query)
    lookup = {(p["name"], p["version"]): p for p in json.loads(raw)["packages"]}
    # Metadata alone includes features activated by other workspace members.
    select = ("--target", target, "-p", "bear-pdf-mobile", "--edges", "normal")
    graph = cargo(root, "tree", *select, "--prefix", "none", "--format", "{p}")
    selected = {}
    for line in graph.splitlines():
        name, version, *_ = line.split()
        key = (name, version.removeprefix("v"))
        pkg = lookup[key]
        if name in FIRST_PARTY and pkg["source"] is None:
            continue
        if pkg["source"] != REGISTRY:
            raise ValueError(f"Review the source and license for {name}")
        selected[key] = pkg
    if not selected:
        raise ValueError(f"No dependencies found for {target}")
    return selected


def contents(path):
    text = path.read_text(encoding="utf-8")
    if not text.strip():
        raise ValueError(f"Missing license text in {path}")
    return text


def named_files(folder):
    if not folder.is_dir():
        return set()
    files = (path for path in folder.iterdir() if path.is_file())
    return {path for path in files if path.name.upper().startswith(LABELS)}


def notice_files(pkg):
    """Include asset licenses such as the fonts and CMaps inside Hayro."""
    folder = Path(pkg["manifest_path"]).parent
    primary = named_files(folder)
    paths = primary | named_files(folder / "assets")
    licensed = any(p.name.upper().startswith(LICENSES) for p in primary)
    if pkg["license_file"]:
        paths.add(folder / pkg["license_file"])
    elif paths and not licensed:
        raise ValueError(f"Missing crate license in {folder}")
    for path in sorted(paths):
        if not path.resolve().is_relative_to(folder.resolve()):
            raise ValueError(f"Notice outside {folder}")
        yield contents(path)


def supplemental(key, pkg, crates):
    """Require a reviewed source for every missing license text."""
    terms = pkg["license"]
    if key in APACHE and terms in {"MIT OR Apache-2.0", "MIT/Apache-2.0"}:
        name, filename = "base64", "LICENSE-APACHE"
    elif key == ("alloc-stdlib", "0.2.4") and terms == "BSD-3-Clause":
        # This crate lives under alloc-no-stdlib in the same upstream tree.
        name, filename = "alloc-no-stdlib", "LICENSE"
    else:
        raise ValueError(f"Missing license for {key}. Review before packaging.")
    matches = [item for (dep, _), item in crates.items() if dep == name]
    if len(matches) != 1:
        raise ValueError(f"Check the common license supplied by {name}")
    provider = matches[0]
    same_repo = provider["repository"] == pkg["repository"]
    if name == "alloc-no-stdlib" and not same_repo:
        raise ValueError("Check the shared alloc-stdlib license")
    path = Path(provider["manifest_path"]).parent / filename
    return contents(path)


def source_url(root):
    if (root / ".git").exists():
        revision = subprocess.check_output(
            ["git", "rev-parse", "--verify", "HEAD"], cwd=root, encoding="utf-8"
        ).strip()
        if re.fullmatch("[a-f0-9]{40,64}", revision):
            return f"{REPO}/tree/{revision}"
    return f"{REPO}/releases"


def entries(root, crates):
    project = "Bear PDF is licensed under GPL-3.0-only.\n\n"
    project += f"Source code and build instructions\n{source_url(root)}"
    yield "Bear PDF", [project, contents(root / "LICENSE")]
    for name, filename in FONTS.items():
        yield name, [contents(root / "assets" / "fonts" / filename)]
    for key, pkg in sorted(crates.items()):
        name, version = key
        license_id = pkg["license"] or "See the attached license"
        info = f"{license_id}\nhttps://crates.io/crates/{name}/{version}"
        texts = list(notice_files(pkg))
        if not texts:
            texts.append(supplemental(key, pkg, crates))
        yield f"{name} {version}", [info, *texts]


def literal(value):
    # Encode all notice text as data, including markup and Unicode separators.
    return json.dumps(value, separators=(",", ":")).replace("<", r"\u003c")


def write_notices(root, destination):
    """Build [title, text] pairs while storing repeated licenses only once."""
    crates = {}
    for target in TARGETS:
        crates.update(target_packages(root, target))
    blocks, index = {}, []
    for title, sections in entries(root, crates):
        refs = [blocks.setdefault(text, len(blocks)) for text in sections]
        index.append([title, refs])
    script = (
        "// Generated by tools/mobile_notices.py. Offline notices.\n"
        "const bearNotices = (() => {\n"
        f"  const blocks = {literal(list(blocks))};\n"
        f"  const index = {literal(index)};\n"
        "  return index.map(([title, refs]) =>\n"
        '    [title, refs.map(id => blocks[id]).join("\\n\\n")]);\n'
        "})();\n"
    )
    destination.write_text(script, encoding="utf-8")
