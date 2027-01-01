"""Prepare the offline UI from Bear PDF fonts and design values."""

import json
import os
import re
import shutil
import tomllib
from pathlib import Path

from mobile_notices import write_notices

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "mobile" / "web"


def rules(selector, properties):
    lines = [f"  --{name}: {value};" for name, value in properties.items()]
    return "\n".join([selector + " {", *lines, "}\n"])


def variables(tokens):
    fonts = tokens["fonts"]
    values = {}
    for name in ["ui", "mono"]:
        values["font-" + name] = ", ".join(fonts[name])
    for name, weight in fonts["weights"].items():
        values["weight-" + name] = weight
    for section, kind in [("text", "text"), ("sizes", "size")]:
        for name, number in tokens[section].items():
            values[f"{kind}-{name}"] = f"{number}px"
    values["overlay-scrim"] = tokens["overlay"]["scrim"]
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))
    default = version["workspace"]["package"]["version"]
    mobile = os.environ.get("BEAR_MOBILE_VERSION", default)
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", mobile):
        raise ValueError("BEAR_MOBILE_VERSION must be three decimal numbers")
    values["version"] = mobile
    return rules(":root", values) + "".join(
        rules(f'[data-theme="{theme}"]', tokens["colors"][theme])
        for theme in ["dark", "light"]
    )


def main():
    assets = ROOT / "assets"
    tokens = json.loads((assets / "tokens.json").read_text("utf-8"))
    (WEB / "tokens.css").write_text(variables(tokens), encoding="utf-8")
    notices = WEB / "notices.generated.js"
    write_notices(ROOT, notices)
    policy = (ROOT / "docs/MOBILE-PRIVACY.md").read_text("utf-8")
    with notices.open("a", encoding="utf-8") as output:
        output.write("const bearPrivacy = " + json.dumps(policy) + ";\n")
    fonts = WEB / "fonts"
    fonts.mkdir(exist_ok=True)
    for path in (assets / "fonts").iterdir():
        if path.name != "Inter-Bold.ttf":
            shutil.copyfile(path, fonts / path.name)
    shutil.copyfile(ROOT / "packaging/bear-pdf-256.png", WEB / "icon.png")


if __name__ == "__main__":
    main()
