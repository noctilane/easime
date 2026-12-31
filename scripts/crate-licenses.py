#!/usr/bin/env python3
"""Writes THIRD_PARTY_CRATES.md: the Rust libraries inside the programs easime
publishes, with the license texts their authors ask to pass on.

    python3 scripts/crate-licenses.py           # write the file
    python3 scripts/crate-licenses.py --check   # fail if it is out of date (CI)

Run it after changing a dependency. Only what is linked into a published
program counts: no build tools, no procedural macros, no test dependencies.
Where a library offers a choice, MIT is taken when it is one of the choices.
"""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY_CRATES.md"

# (manifest, package, target): every program and library in the packages.
PUBLISHED = [
    ("Cargo.toml", "easime", "x86_64-unknown-linux-gnu"),
    ("settings/kde/Cargo.toml", "easime-settings", "x86_64-unknown-linux-gnu"),
    ("Cargo.toml", "frontend-tsf", "x86_64-pc-windows-msvc"),
    ("Cargo.toml", "frontend-tsf", "i686-pc-windows-msvc"),
    ("Cargo.toml", "easime-cli", "x86_64-pc-windows-msvc"),
    ("settings/windows/Cargo.toml", "easime-settings-windows", "x86_64-pc-windows-msvc"),
]


def cargo(*args):
    result = subprocess.run(["cargo", *args], cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(result.stderr)
    return result.stdout


def crates():
    """{(name, version): (license, folder)} of what is linked in."""
    folders = {}
    for manifest in sorted({m for m, _, _ in PUBLISHED}):
        for package in json.loads(cargo("metadata", "--locked", "--format-version", "1", "--manifest-path", manifest))["packages"]:
            if package["source"]:
                folders[package["name"], package["version"]] = (package["license"] or "", pathlib.Path(package["manifest_path"]).parent)
    found = {}
    for manifest, package, target in PUBLISHED:
        tree = cargo("tree", "--locked", "--manifest-path", manifest, "-p", package, "--target", target,
                     "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}")
        for line in tree.splitlines():
            match = re.match(r"(\S+) v(\S+)", line)
            if match and match.groups() in folders:
                found[match.groups()] = folders[match.groups()]
    return dict(sorted(found.items()))


def texts(license, folder):
    """The license texts to pass on: MIT where it may be chosen, or all of them."""
    files = sorted(f for f in folder.iterdir() if f.is_file() and re.match(r"(?i)(un)?licen[sc]e|copying|notice", f.name))
    choices = re.split(r"\s+OR\s+|/", license)
    if len(choices) > 1 and "MIT" in choices:
        files = [f for f in files if re.search(r"(?i)mit", f.name)] or files
    return [f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() for f in files]


def main():
    found = crates()
    rows = [f"| {name} | {version} | {license} |" for (name, version), (license, _) in found.items()]
    if "--check" in sys.argv[1:]:
        listed = [line for line in OUT.read_text(encoding="utf-8").splitlines() if re.match(r"\| \S+ \| \d", line)]
        if listed != rows:
            print("\n".join(f"  {sign} {row}" for sign, a, b in (("missing:", rows, listed), ("no longer used:", listed, rows)) for row in a if row not in b))
            sys.exit("THIRD_PARTY_CRATES.md is out of date: run python3 scripts/crate-licenses.py")
        print(f"THIRD_PARTY_CRATES.md lists the {len(rows)} libraries in the published programs")
        return
    by_text, without = {}, []
    for (name, version), (license, folder) in found.items():
        own = texts(license, folder)
        if not own:
            without.append(f"{name} {version} ({license})")
        for text in own:
            by_text.setdefault(text, []).append(f"{name} {version}")
    out = [
        "# Rust libraries in easime", "",
        "The programs easime publishes (the Linux packages and the Windows installer) contain these libraries",
        "from crates.io. Written by `scripts/crate-licenses.py`; do not edit it by hand. Other third-party data:",
        "[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).", "",
        "| Library | Version | License |", "|---|---|---|", *rows, "",
    ]
    if without:
        out += ["These come without a license file of their own; the license they name is in the table: " + ", ".join(without) + ".", ""]
    out += ["## License texts", ""]
    for text, names in sorted(by_text.items(), key=lambda item: item[1]):
        fence = "```" if "```" not in text else "````"
        out += ["### " + ", ".join(names), "", fence, text, fence, ""]
    OUT.write_text("\n".join(out), encoding="utf-8", newline="\n")
    print(f"{OUT.name}: {len(rows)} libraries, {len(by_text)} texts, {OUT.stat().st_size} bytes; without a text: {without}")


main()
