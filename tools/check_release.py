"""Check desktop release versions, links, package names and optional assets."""

import argparse
import hashlib
import re
import shlex
import subprocess
import tomllib
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
REPO = "https://github.com/xTheBearx/bear-pdf"
TEMPLATE = "integration/release-notes.md"
WORKFLOW = ".github/workflows/release.yml"
SUMS = "SHA256SUMS"
SIG = SUMS + ".sig"
ARCHES = ("x64", "arm64")
FORMATS = {
    "win": "windows-{}-setup.exe",
    "zip": "windows-{}.zip",
    "linux": "linux-{}.tar.gz",
    "deb": "linux-{}.deb",
    "rpm": "linux-{}.rpm",
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def document(path):
    return path.read_text(encoding="utf-8")


def dependency_entries(manifest):
    tables = (manifest, *manifest.get("target", {}).values())
    for table in tables:
        for group in ("dependencies", "dev-dependencies", "build-dependencies"):
            yield from table.get(group, {}).items()


def check_dependencies(manifest, location, version, members):
    package = manifest["package"]
    name = package["name"]
    own = package["version"]
    require(own in ({"workspace": True}, version), f"{name} needs {version}")
    for key, spec in dependency_entries(manifest):
        if not isinstance(spec, dict) or "path" not in spec:
            require(key not in members.values(),
                    f"{name} needs a path to {key}")
            continue
        target = (location / spec["path"]).resolve()
        require(members.get(target) == spec.get("package", key),
                f"{name} has the wrong local path for {key}")
        require(spec.get("version") == version,
                f"{name} needs {key} version {version}")
    return name


def check_renderer(root, manifest, lock):
    """Only the pinned desktop renderer may add a local nonmember."""
    patches = manifest.get("patch", {}).get("crates-io", {})
    require(patches == {"eframe": {"path": "vendor/eframe"}},
            "Expected the local eframe patch at vendor/eframe")
    path = root / "vendor/eframe/Cargo.toml"
    package = tomllib.loads(document(path))["package"]
    require((package["name"], package["version"]) == ("eframe", "0.38.1"),
            "Review the eframe patch before updating its version")
    copies = [p for p in lock if p["name"] == "eframe"]
    require(len(copies) == 1 and "source" not in copies[0],
            "Cargo.lock must use only the local eframe")
    return package["name"], package["version"]


def check_versions(root, tag):
    root_manifest = tomllib.loads(document(root / "Cargo.toml"))
    workspace = root_manifest["workspace"]
    version = workspace["package"]["version"]
    part = r"(?:0|[1-9][0-9]*)"
    require(re.fullmatch(rf"{part}\.{part}\.{part}", version),
            f"Expected a stable X.Y.Z release, found {version}")
    require(tag is None or tag == "v" + version,
            f"Requested tag {tag} differs from Cargo.toml v{version}")
    folders = [(root / item).resolve() for item in workspace["members"]]
    manifests = {p: tomllib.loads(document(p / "Cargo.toml")) for p in folders}
    members = {p: data["package"]["name"] for p, data in manifests.items()}
    expected = set()
    for location, manifest in manifests.items():
        name = check_dependencies(manifest, location, version, members)
        expected.add((name, version))
    lock = tomllib.loads(document(root / "Cargo.lock"))["package"]
    expected.add(check_renderer(root, root_manifest, lock))
    actual = [(p["name"], p["version"]) for p in lock if "source" not in p]
    require(sorted(actual) == sorted(expected),
            f"Cargo.lock local packages must match workspace v{version}")
    return version


def downloads(version):
    prefix = f"bear-pdf-{version}-"
    links = {
        f"{kind}-{arch}": prefix + filename.format(arch)
        for kind, filename in FORMATS.items() for arch in ARCHES
    }
    return dict(links, mac=prefix + "macos.dmg", checksums=SUMS, signature=SIG)


def package_list(workflow, version):
    """Read the publish job's filename list without executing shell code."""
    match = re.search(r"\bpackages=\(([^)]*)\)", workflow)
    require(match, f"{WORKFLOW} has no packages array")
    names = []
    for word in shlex.split(match[1], comments=True):
        words = [word.replace("$version", version)]
        for group in re.findall(r"\{[^{}]*\}", word):
            options = group[1:-1].split(",")
            words = [item.replace(group, option, 1)
                     for item in words for option in options]
        names.extend(words)
    return names


def check_workflow(root, version, packages):
    workflow = document(root / WORKFLOW)
    publish = workflow.partition("\n  publish:")[2]
    require(sorted(package_list(publish, version)) == sorted(packages),
            f"{WORKFLOW} publish list differs from desktop package names")
    for command in (
        'bash ../packaging/manifest.sh verify "$version" .',
        'gh release create "v$version" "${packages[@]}" SHA256SUMS SHA256SUMS.sig',
        "integration/release-notes.md",
    ):
        require(command in publish, f"{WORKFLOW} must contain {command}")
    for platform in ("linux", "windows", "macos"):
        check_packager(root, workflow, platform, packages)
    check_windows_signing(root, workflow)
    upgrade = "integration/test-windows-upgrade.ps1"
    before = workflow.partition("\n  publish:")[0]
    tests = before.partition("\n  windows-test:")[2]
    require(upgrade in tests.replace("\\", "/") and (root / upgrade).is_file(),
            "Windows release job must run the installer upgrade test")


def check_windows_signing(root, workflow):
    jobs = workflow.partition("\n  windows:")[2]
    windows = jobs.partition("\n  windows-test:")[0]
    require("\n    environment: release\n" in windows,
            "Windows signing requires the release environment")
    step = windows.partition("\n      - name: Sign and pack\n")[2]
    step = step.split("\n      - ")[0]
    env = step.partition("        env:\n")[2].partition("        run:")[0]
    require('          WIN_SIGN_REQUIRED: "1"\n' in env,
            "Windows signing must be mandatory on release tags")
    for name in ("WINDOWS_CERTIFICATE", "WINDOWS_CERTIFICATE_PASSWORD"):
        secret = "${{ secrets." + name + " }}"
        require(f"          {name}: {secret}\n" in env
                and workflow.count(secret) == 1,
                f"{name} must be scoped to Sign and pack")
    require("bash packaging/windows.sh " in step,
            "The Windows packager must run in the signing step")
    require('bash packaging/manifest.sh sign "$VERSION" packages' in step,
            "Sign the release manifest in the signing job")
    package = document(root / "packaging/windows.sh")
    for file in ("$work/$name/bear-pdf.exe", "$output/$name-setup.exe"):
        require(f'bash packaging/sign.sh "{file}"' in package.splitlines(),
                f"Missing Windows signing step for {file}")
    installer = document(root / "packaging/windows.nsi").splitlines()
    finalize = """!uninstfinalize 'bash "${SIGN}" "%1"' = 0"""
    require('"-DSIGN=$PWD/packaging/sign.sh"' in package
            and finalize in installer, "The uninstaller must be signed")


def check_packager(root, workflow, platform, packages):
    script = f"packaging/{platform}.sh"
    source = document(root / script)
    require(script in workflow, f"{WORKFLOW} does not call {script}")
    if platform == "macos":
        require("$output/bear-pdf-$version-macos.dmg" in source,
                f"{script} must produce the universal DMG")
        return
    require("packaging/readme.sh" in source,
            f"{script} must stage release-specific documentation")
    require(f'name="bear-pdf-$version-{platform}-$arch"' in source,
            f"{script} uses the wrong package name")
    for arch in ARCHES:
        require(f"name: {platform}-{arch}," in workflow,
                f"{WORKFLOW} has no {platform}-{arch} build")
    for package in packages:
        if f"-{platform}-x64" in package:
            suffix = package.split("-x64", 1)[1]
            require(f"$output/$name{suffix}" in source,
                    f"{script} does not produce {package}")


def anchors(path):
    headings = re.findall(r"^#{1,6} (.+)$", document(path), re.MULTILINE)
    for title in headings:
        yield re.sub(r"[^\w -]", "", title.lower().strip()).replace(" ", "-")


def check_local_link(root, page, target, version):
    """Check inline links in this project's Markdown, including fragment IDs."""
    prefix = f"{REPO}/blob/v{version}/"
    if target.startswith(f"{REPO}/blob/"):
        require(target.startswith(prefix), f"Expected tagged link for {target}")
        page, target = root / "README.md", target.removeprefix(prefix)
    url = urlsplit(target)
    if url.scheme:
        return
    path = (page.parent / unquote(url.path)).resolve() if url.path else page
    require(path.is_relative_to(root) and path.is_file(),
            f"{page.name} links to missing {target}")
    if url.fragment:
        require(unquote(url.fragment) in anchors(path),
                f"{page.name} links to missing heading {target}")


def check_links(root, page, content, version):
    for target in re.findall(r"\]\(([^\s)]+)\)", content):
        check_local_link(root, page, target, version)


def check_notes(root, version, links):
    base = f"{REPO}/releases/download/v{version}"
    notes = document(root / TEMPLATE)
    require(notes.startswith("Bear PDF @VERSION@ "),
            f"{TEMPLATE} must identify the current Bear PDF version")
    notes = notes.replace("@VERSION@", version).replace("@DOWNLOAD@", base)
    require(not re.search(r"@[A-Z_]+@", notes), "Unknown notes placeholder")
    pairs = re.findall(r"^\[([^\]]+)\]:\s*(\S+)", notes, re.MULTILINE)
    refs = dict(pairs)
    require(len(pairs) == len(refs), "Duplicate release notes references")
    used = set(re.findall(r"\]\[([^\]]+)\]", notes))
    require(used == set(refs), "Missing or unused release notes references")
    for key, filename in links.items():
        require(refs.get(key) == f"{base}/{filename}",
                f"Expected {key} to link to {filename}")
    check_links(root, root / TEMPLATE, notes, version)
    for guide in ("README.md#install-on-desktop", "docs/MOBILE.md"):
        target = f"{REPO}/blob/v{version}/{guide}"
        require(f"]({target})" in notes, f"Missing tagged link to {guide}")
    for relative in ("README.md", "DEVELOPMENT.md", "docs/MOBILE.md"):
        page = root / relative
        check_links(root, page, document(page), version)
    return notes


def check_assets(directory, packages):
    require(directory.is_dir(), f"Missing release directory {directory}")
    files = {p.name for p in directory.iterdir() if p.is_file()}
    expected = packages | {SUMS, SIG}
    require(files == expected,
            f"Unexpected or missing files {files ^ expected}")
    lines = document(directory / SUMS).splitlines()
    checksums = {}
    for line in lines:
        match = re.fullmatch(r"([a-f0-9]{64})  (.+)", line)
        require(match, f"Invalid {SUMS} entry {line}")
        require(match[2] not in checksums, f"Duplicate {SUMS} entry {match[2]}")
        checksums[match[2]] = match[1]
    require(set(checksums) == packages, f"{SUMS} misses or adds a package")
    for name in sorted(packages):
        path = directory / name
        require(path.stat().st_size > 0, f"Empty release asset {name}")
        with path.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        require(digest == checksums[name], f"Checksum mismatch for {name}")


def verify_publisher(root, version, directory):
    command = ["bash", root / "packaging/manifest.sh", "verify", version,
               directory.resolve()]
    result = subprocess.run(command, capture_output=True)
    require(result.returncode == 0, "Invalid release manifest signature or order")


def check(root, tag=None, assets=None, notes=None):
    version = check_versions(root, tag)
    links = downloads(version)
    packages = set(links.values()) - {SUMS, SIG}
    check_workflow(root, version, packages)
    expected = check_notes(root, version, links)
    if notes is not None:
        require(document(notes) == expected, "Rendered release notes differ")
    if assets is not None:
        check_assets(assets, packages)
        verify_publisher(root, version, assets)
    return version, len(packages)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag", nargs="?", help="planned stable tag (vX.Y.Z)")
    parser.add_argument("--assets", type=Path, help="desktop release directory")
    parser.add_argument("--notes", type=Path, help="rendered release notes")
    args = parser.parse_args()
    try:
        version, count = check(ROOT, args.tag, args.assets, args.notes)
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"Release check failed: {error}\n")
    result = "verified" if args.assets else "expected"
    summary = f"{count} packages + {SUMS} + {SIG} {result}"
    print(f"Bear PDF v{version} checks passed, {summary}")


if __name__ == "__main__":
    main()
