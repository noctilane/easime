#!/usr/bin/env python3
"""Checks the texts of the Windows installer (loc/<culture>/{msi,setup}.wxl): every
language has the same texts with the same placeholders, and Windows Installer can
store them. The CI runs it; WiX itself does not notice a text missing in setup.exe.

    python3 packaging/windows/check-texts.py
"""
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

LOC = pathlib.Path(__file__).resolve().parent / "loc"
# The code page an MSI keeps each language in, and the language id.
CULTURES = {
    "en-US": ("1252", "1033"), "ko-KR": ("949", "1042"), "ja-JP": ("932", "1041"),
    "zh-TW": ("950", "1028"), "zh-CN": ("936", "2052"),
}
# Columns of the MSI's tables: a longer text is cut or refused.
LONGEST = {"Title": 64, "": 255}


def read(culture, name):
    root = ET.parse(LOC / culture / f"{name}.wxl").getroot()
    return root, {s.get("Id"): s.get("Value") for s in root}


def placeholders(text):
    return sorted(re.findall(r"\[\w+\]|<a [^>]*>|</a>", text))


problems = []
if {p.name for p in LOC.iterdir()} != set(CULTURES):
    problems.append(f"the folders in loc are not {sorted(CULTURES)}")
for name in "msi", "setup":
    _, english = read("en-US", name)
    for culture, (code_page, language) in CULTURES.items():
        where = f"{culture}/{name}.wxl"
        root, texts = read(culture, name)
        if root.get("Culture").lower() != culture.lower():
            problems.append(f"{where}: Culture is {root.get('Culture')}")
        expected = ("Codepage", code_page) if name == "msi" else ("Language", language)
        if root.get(expected[0]) != expected[1]:
            problems.append(f"{where}: {expected[0]} is not {expected[1]}")
        for missing in english.keys() ^ texts.keys():
            problems.append(f"{where}: {missing} is not in both this language and English")
        for id, text in texts.items():
            if id in english and placeholders(text) != placeholders(english[id]):
                problems.append(f"{where}: {id} has other placeholders than the English text")
            if name == "msi":
                try:
                    text.encode(f"cp{code_page}")
                except UnicodeEncodeError as error:
                    problems.append(f"{where}: {id}: {error}")
                if id != "LicenseIntro" and len(text) > LONGEST["Title" if id.endswith("Title") else ""]:
                    problems.append(f"{where}: {id} is too long ({len(text)})")
if problems:
    sys.exit("\n".join(problems))
print(f"the installer's texts are complete in {len(CULTURES)} languages")
