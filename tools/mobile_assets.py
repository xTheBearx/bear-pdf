"""Prepare the offline UI from Bear PDF fonts and design values."""

import json
import shutil
import tomllib
from pathlib import Path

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
    values["version"] = version["workspace"]["package"]["version"]
    return rules(":root", values) + "".join(
        rules(f'[data-theme="{theme}"]', tokens["colors"][theme])
        for theme in ["dark", "light"]
    )


def main():
    assets = ROOT / "assets"
    tokens = json.loads((assets / "tokens.json").read_text("utf-8"))
    (WEB / "tokens.css").write_text(variables(tokens), encoding="utf-8")
    fonts = WEB / "fonts"
    fonts.mkdir(exist_ok=True)
    for path in (assets / "fonts").iterdir():
        if path.name != "Inter-Bold.ttf":
            shutil.copyfile(path, fonts / path.name)
    shutil.copyfile(ROOT / "packaging/bear-pdf-256.png", WEB / "icon.png")


if __name__ == "__main__":
    main()
