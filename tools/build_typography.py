#!/usr/bin/env python3
"""Build deterministic OFL font subsets for Dịch Trận from pinned sources.

Run: python3 tools/build_typography.py PATH_TO_DOWNLOADED_SOURCES
Inputs: original TTFs and OFL texts, see docs/design-language.md.
Requires fontTools 4.61.1. No network access or system font dependencies.
"""
import hashlib
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parents[1]
SOURCE = Path(sys.argv[1])
BRAND = ROOT / "assets/brand/fonts"
PIECES = ROOT / "crates/render/assets"
EXPECTED = {
    "NotoSerif.ttf": "4d8e6761424656867019081a1a01336f3cb086982682698714054fc33f782713",
    "LXGWWenKaiTC-Bold.ttf": "5c9feadfd928f3ae3860e7d001ad3d0d0c55b0157fff08cd4d51b51aca677f23",
    "OFL-NotoSerif.txt": "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a",
    "OFL-WenKaiTC.txt": "4fff27d35db0e22cd81d58da6f20e09f415cf354a3338e3cf1fc0eb9222c7174",
}

for filename, digest in EXPECTED.items():
    assert hashlib.sha256((SOURCE / filename).read_bytes()).hexdigest() == digest, filename


def rename(font, family, style, postscript):
    names = font["name"]
    values = {1: family, 2: style, 3: postscript + ";DichTran;2026", 4: family + " " + style,
              6: postscript, 16: family, 17: style}
    for record in names.names:
        if record.nameID in values:
            record.string = values[record.nameID].encode(record.getEncoding(), errors="replace")
    for name_id, text in values.items():
        names.setName(text, name_id, 3, 1, 0x409)


def save(font, chars, family, style, postscript, output):
    present = set(font.getBestCmap())
    missing = chars - present
    if missing:
        raise ValueError("Missing glyphs: " + " ".join(f"U+{x:04X}" for x in sorted(missing)))
    rename(font, family, style, postscript)
    options = subset.Options()
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.name_legacy = True
    options.recalc_timestamp = False
    sub = subset.Subsetter(options=options)
    sub.populate(unicodes=chars)
    sub.subset(font)
    font.recalcTimestamp = False
    font.save(output)
    assert chars <= set(TTFont(output).getBestCmap())
    print(output.name, output.stat().st_size, hashlib.sha256(output.read_bytes()).hexdigest())


base = TTFont(SOURCE / "NotoSerif.ttf", recalcTimestamp=False)
# Latin, Vietnamese, punctuation and existing UI coverage; include all original
# Inter characters that Noto Serif provides, plus precomposed Vietnamese.
old = set(TTFont(BRAND / "Inter-Regular.ttf").getBestCmap())
available = set(base.getBestCmap())
chars = (old & available) | set(range(0x1EA0, 0x1EFA)) | set(range(0x20, 0x7F))
for weight, style in [(500, "Medium"), (600, "SemiBold")]:
    instance = instantiateVariableFont(base, {"wdth": 100, "wght": weight}, inplace=False)
    save(instance, chars, "Dich Tran Thu Tich", style, f"DichTranThuTich-{style}",
         BRAND / f"DichTranThuTich-{style}.ttf")

han = set(TTFont(PIECES / "DichTranHanPieces-Bold.otf").getBestCmap())
save(TTFont(SOURCE / "LXGWWenKaiTC-Bold.ttf", recalcTimestamp=False), han,
     "Dich Tran Han Kai", "Bold", "DichTranHanKai-Bold", PIECES / "DichTranHanKai-Bold.ttf")
# Preserve the original license text; normalize trailing whitespace only.
for source, target in [("OFL-NotoSerif.txt", BRAND / "OFL-Thu-Tich.txt"),
                       ("OFL-WenKaiTC.txt", PIECES / "OFL-Han-Kai.txt")]:
    lines = (SOURCE / source).read_text(encoding="utf-8").splitlines()
    target.write_text("\n".join(line.rstrip() for line in lines) + "\n", encoding="utf-8")

# fontdue does not run OpenType GSUB; map the existing tabular alternates
# into the numeric font's cmap so clocks truly have a fixed digit width.
inter_path = BRAND / "Inter-Medium.ttf"
assert hashlib.sha256(inter_path.read_bytes()).hexdigest() == "6c21ea705a5bdf110866456ed2612cc9490f3b2f9ac1e153fda2d1bed7227589"
inter = TTFont(inter_path, recalcTimestamp=False)
mapping = {}
for rec in inter["GSUB"].table.FeatureList.FeatureRecord:
    if rec.FeatureTag == "tnum":
        for index in rec.Feature.LookupListIndex:
            for subtable in inter["GSUB"].table.LookupList.Lookup[index].SubTable:
                mapping.update(subtable.mapping)
clock_chars = set(map(ord, "0123456789:"))
tabular = {code: mapping[inter.getBestCmap()[code]] for code in clock_chars}
for table in inter["cmap"].tables:
    if table.isUnicode():
        for code in clock_chars:
            if code in table.cmap:
                table.cmap[code] = tabular[code]
cmap = inter.getBestCmap()
assert len({inter["hmtx"].metrics[cmap[ord(c)]][0] for c in "0123456789"}) == 1
save(inter, clock_chars, "Dich Tran Clock", "Medium", "DichTranClock-Medium",
     BRAND / "DichTranClock-Medium.ttf")
