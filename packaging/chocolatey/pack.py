#!/usr/bin/env python3
"""Packs out/ (made by update.sh) into out/echoclip.<version>.nupkg without Windows: a .nupkg is a zip with the
nuspec, the tools folder and three small files of the Open Packaging layout - the same parts "choco pack" writes.
Use: python3 pack.py   (after bash update.sh 2.0.39)"""
import pathlib
import re
import sys
import uuid
import zipfile

out = pathlib.Path(__file__).resolve().parent / "out"
nuspec = (out / "echoclip.nuspec").read_text(encoding="utf-8")
m = re.search(r"<id>([^<]+)</id>.*?<version>([^<]+)</version>", nuspec, re.S)
if not m or "@VERSION@" in nuspec:
    sys.exit("out/echoclip.nuspec isn't filled in - run update.sh <version> first")
pid, ver = m.group(1), m.group(2)
# the packed nuspec has no <files> list (choco pack drops it too: the files are in the zip)
packed = re.sub(r"\s*<files>.*?</files>", "", nuspec, flags=re.S)

def field(tag):
    f = re.search(rf"<{tag}>(.*?)</{tag}>", nuspec, re.S)
    return f.group(1).strip() if f else ""

psmdcp = f"package/services/metadata/core-properties/{uuid.uuid4().hex}.psmdcp"
types = (
    '<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
    '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml" />'
    '<Default Extension="psmdcp" ContentType="application/vnd.openxmlformats-package.core-properties+xml" />'
    '<Default Extension="nuspec" ContentType="application/octet" />'
    '<Default Extension="ps1" ContentType="application/octet" /></Types>'
)
rels = (
    '<?xml version="1.0" encoding="utf-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
    f'<Relationship Type="http://schemas.microsoft.com/packaging/2010/07/manifest" Target="/{pid}.nuspec" Id="R1" />'
    f'<Relationship Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="/{psmdcp}" Id="R2" />'
    "</Relationships>"
)
core = (
    '<?xml version="1.0" encoding="utf-8"?><coreProperties xmlns:dc="http://purl.org/dc/elements/1.1/" '
    'xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" '
    'xmlns="http://schemas.openxmlformats.org/package/2006/metadata/core-properties">'
    f"<dc:creator>{field('authors')}</dc:creator><dc:description>{field('summary')}</dc:description>"
    f"<dc:identifier>{pid}</dc:identifier><version>{ver}</version><keywords>{field('tags')}</keywords>"
    f"<dc:title>{field('title')}</dc:title></coreProperties>"
)
dest = out / f"{pid}.{ver}.nupkg"
with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("[Content_Types].xml", types)
    z.writestr("_rels/.rels", rels)
    z.writestr(f"{pid}.nuspec", packed)
    z.writestr(psmdcp, core)
    for f in sorted((out / "tools").rglob("*")):
        if f.is_file():
            z.write(f, f.relative_to(out).as_posix())
print(dest)
