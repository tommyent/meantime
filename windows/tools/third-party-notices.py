#!/usr/bin/env python3
"""Writes windows/THIRD-PARTY-NOTICES.txt: the licence notices of the crates built into meantime.exe
for the two Windows targets, and of the fonts egui embeds.

    cd windows && python3 tools/third-party-notices.py [--offline] [--check]

Asks `cargo tree` which crates meantime.exe is built from and reads their licence files from the crate
sources in Cargo's registry folder; Cargo downloads any that are missing unless `--offline` is given.
Needs Python 3 and Cargo, nothing else. `--check` leaves the notices file untouched and fails when stale.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

WINDOWS = Path(__file__).resolve().parent.parent
OUT = WINDOWS / "THIRD-PARTY-NOTICES.txt"
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]
PROGRAMS = ["meantime-app"]  # meantime.exe
LICENCE_FILE = re.compile(r"^(licen[sc]e|copying|notice|unlicense|copyright|patents)", re.I)
FONTS_CRATE = "epaint_default_fonts"
FONT_LICENCES = {
    "Hack-Regular.ttf": "Hack-Regular.txt",
    "Ubuntu-Light.ttf": "UFL.txt",
    "NotoEmoji-Regular.ttf": "OFL.txt",
    "emoji-icon-font.ttf": "emoji-icon-font-mit-license.txt",
    "egui-icons.ttf": "emoji-icon-font-mit-license.txt",
}
RULE = "=" * 100


def cargo(*args):
    run = subprocess.run(["cargo", *args], cwd=WINDOWS, capture_output=True, text=True)
    if run.returncode != 0:
        sys.exit(f"cargo {' '.join(args)} failed:\n{run.stderr}")
    return run.stdout


def built_in(target, ours, flags):
    tree = cargo(
        "tree", "--locked", "-e", "normal", "--target", target, "--prefix", "none", "--format", "{p}|{f}",
        *[arg for name in PROGRAMS for arg in ("-p", name)], *flags,
    )
    crates = {}
    for line in filter(str.strip, tree.splitlines()):
        package, _, features = line.replace(" (*)", "").partition("|")
        name, version = package.split()[:2]
        if name not in ours:
            crates[(name, version.lstrip("v"))] = set(filter(None, features.split(",")))
    return crates


def tidy(text):
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").split("\n")).strip()


def embedded_fonts(crate_dir, features):
    fonts, condition = [], None
    for line in (crate_dir / "src" / "lib.rs").read_text(encoding="utf-8").splitlines():
        line = line.strip()
        gate = re.match(r'#\[cfg\(feature = "([^"]+)"\)\]', line)
        font = re.search(r'include_bytes!\("\.\./fonts/([^"]+)"\)', line)
        if gate:
            condition = gate.group(1)
        elif font:
            if condition is None or condition in features:
                fonts.append(font.group(1))
            condition = None
        elif line and not line.startswith("//"):
            condition = None
    unknown = [f for f in fonts if f not in FONT_LICENCES]
    assert fonts and not unknown, f"{FONTS_CRATE} embeds fonts this script has no licence file for: {unknown}"
    return fonts


def main():
    flags = [a for a in sys.argv[1:] if a != "--check"]
    packages, crates = {}, {}
    for target in TARGETS:
        meta = json.loads(cargo("metadata", "--format-version", "1", "--locked", "--filter-platform", target, *flags))
        packages.update({(p["name"], p["version"]): p for p in meta["packages"]})
        ours = {p["name"] for p in meta["packages"] if p["source"] is None}
        assert set(PROGRAMS) <= ours, "the workspace no longer has meantime-app"
        for crate, features in built_in(target, ours, flags).items():
            entry = crates.setdefault(crate, [set(), []])
            entry[0].update(features)
            entry[1].append(target)
    assert len(crates) > 50 and all(crate in packages for crate in crates), "cargo tree's list could not be read"

    texts = {}
    without, rows, fonts, font_features = [], [], [], set()
    for (name, version), (features, targets) in sorted(crates.items()):
        package = packages[(name, version)]
        crate_dir = Path(package["manifest_path"]).parent
        files = sorted(f for f in crate_dir.iterdir() if f.is_file() and LICENCE_FILE.match(f.name))
        if package.get("license_file"):
            files.append(crate_dir / package["license_file"])
        if name == FONTS_CRATE:
            font_features = features - {"default"}
            fonts = embedded_fonts(crate_dir, features)
            files += [crate_dir / "fonts" / f for f in sorted({FONT_LICENCES[font] for font in fonts})]
        for f in dict.fromkeys(files):
            texts.setdefault(tidy(f.read_text(encoding="utf-8", errors="replace")), []).append(
                f"{name} {version} ({f.relative_to(crate_dir).as_posix()})"
            )
        licence = package.get("license") or f"see {package.get('license_file')}"
        only = "" if len(targets) == len(TARGETS) else f"  [{', '.join(t.split('-')[0] for t in targets)} only]"
        rows.append(f"{name} {version}  |  {licence}  |  {package.get('repository') or 'no repository named'}{only}")
        if not files:
            assert "Apache-2.0" in licence or "BSL-1.0" in licence, (
                f"{name} {version} has no licence file and does not offer Apache-2.0 or BSL-1.0"
            )
            authors = ", ".join(package.get("authors") or []) or "no authors named"
            without.append(f"{name} {version}  |  {licence}  |  {authors}")
    assert fonts, f"{FONTS_CRATE} is no longer built in: check where egui's fonts come from"
    assert any("Apache License" in text and "Version 2.0" in text for text in texts), "no Apache-2.0 text found"

    out = [
        "Meantime for Windows: third-party notices",
        "",
        "Meantime for Windows (meantime.exe) is built from the open-source Rust crates listed here, and",
        "embeds the fonts listed below. Their licences ask that these notices travel with the program.",
        "",
        "This file is generated: cd windows && python3 tools/third-party-notices.py",
        "It covers every crate meantime.exe is built from through normal dependencies, as",
        f"`cargo tree -e normal` lists them for {' and '.join(TARGETS)}.",
        "Crates used only to build or to test are left out.",
        "",
        RULE, f"CRATES ({len(rows)}): name and version | licence | source", RULE, *rows, "",
        RULE, "FONTS embedded in meantime.exe by egui", RULE,
        f"From the crate {FONTS_CRATE} (optional features on: {', '.join(sorted(font_features)) or 'none'}):",
        *[f"  {font}: {FONT_LICENCES[font]}" for font in fonts],
        "Their licence texts are below, each under the crate's name with its file in fonts/.",
        "Meantime also reads Segoe UI Variable from the PC's own Fonts folder when it runs; that font is not inside",
        "the program.",
        "",
        RULE, "THE RUST STANDARD LIBRARY", RULE,
        "Meantime contains the Rust standard library, licensed MIT OR Apache-2.0 like most crates above. Its",
        "notices, and those of the libraries it contains, are in COPYRIGHT-library.html, which a download of the",
        "program carries beside this file. It comes from the Rust toolchain that built it: share/doc/rust",
        "under the folder `rustc --print sysroot` names.",
        "",
    ]
    if without:
        out += [
            RULE, f"CRATES WHOSE PACKAGE HOLDS NO LICENCE FILE ({len(without)}): name and version | licence | authors",
            RULE, "Their manifests name the licence shown (Apache-2.0 text is among those below; BSL-1.0 does not",
            "require reproducing its text in compiled binaries).", *without, "",
        ]
    out += [RULE, f"LICENCE TEXTS ({len(texts)} different texts)", RULE, ""]
    for text, users in sorted(texts.items(), key=lambda item: item[1][0].lower()):
        out += [RULE, "From: " + "; ".join(users), RULE, text, ""]
    result = "\n".join(out).rstrip("\n") + "\n"

    print(
        f"{len(rows)} crates, {len(texts)} different licence texts, {len(without)} crates without a licence file, "
        f"fonts: {', '.join(fonts)}"
    )
    if "--check" in sys.argv[1:]:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != result:
            sys.exit(f"{OUT.name} is stale: run tools/third-party-notices.py")
        print(f"{OUT.name} is up to date")
    else:
        with open(OUT, "w", encoding="utf-8", newline="\n") as f:
            f.write(result)
        print(f"wrote {OUT.name}: {len(result.encode('utf-8'))} bytes")


if __name__ == "__main__":
    main()
