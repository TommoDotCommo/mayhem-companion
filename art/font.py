"""Makes the app's fonts: the banner's Bricolage Grotesque, in the weights the app uses.

    pip install fonttools
    python art/font.py BricolageGrotesque.ttf

egui only knows the old `kern` table, so the pairs that matter are copied into one. The two for small text
stand in for Segoe UI, which also fills in for letters they lack. They sit on a line the way it does and
take as much room."""
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0
from fontTools.varLib import instancer

OUT = Path(__file__).parent.parent / "assets/fonts"
# How heavy, for which size, how wide, and whether it's for small text
STYLES = {"ExtraBold": (800, 30, 100, False), "SemiBold": (650, 14, 93, True), "Medium": (480, 13, 93, True)}
# Above and below the line, for each unit of size
SEGOE = (1.079, 0.251)
# Western and Central European names, and the signs used beside numbers
KEEP = [*range(0x20, 0x7F), *range(0xA0, 0x180), 0x2BC, *range(0x2010, 0x2027), 0x2030, 0x2032, 0x2039, 0x203A, 0x20AC, 0x2122, 0x2212, 0x2248, 0x2264, 0x2265]
PAIRS = [*range(0x21, 0x7F), 0x2019, 0x2212]


def value(subtable, a, b):
    """How far this pair moves together, or None if the table says nothing about it."""
    if a not in subtable.Coverage.glyphs:
        return None
    if subtable.Format == 1:
        pairs = subtable.PairSet[subtable.Coverage.glyphs.index(a)].PairValueRecord
        found = next((p for p in pairs if p.SecondGlyph == b), None)
    else:
        first = subtable.Class1Record[subtable.ClassDef1.classDefs.get(a, 0)]
        found = first.Class2Record[subtable.ClassDef2.classDefs.get(b, 0)]
    return found and getattr(found.Value1, "XAdvance", 0)


def kerning(font):
    gpos, names = font["GPOS"].table, font.getBestCmap()
    lookups = {i for f in gpos.FeatureList.FeatureRecord if f.FeatureTag == "kern" for i in f.Feature.LookupListIndex}
    tables = [[getattr(s, "ExtSubTable", s) for s in gpos.LookupList.Lookup[i].SubTable] for i in sorted(lookups)]
    glyphs = [names[c] for c in PAIRS if c in names]
    out = {}
    for a in glyphs:
        for b in glyphs:
            by = sum(next((v for s in subtables if (v := value(s, a, b)) is not None), 0) for subtables in tables)
            if by:
                out[a, b] = by
    assert len(out) < 10_900, "more than the table can hold"
    return out


def small(font):
    """Lines like Segoe UI's, and digits that are all as wide, as egui can't ask for those."""
    up, down = (round(v * font["head"].unitsPerEm) for v in SEGOE)
    line, more = font["hhea"], font["OS/2"]
    line.ascent, line.descent, line.lineGap = up, -down, 0
    more.sTypoAscender, more.sTypoDescender, more.sTypoLineGap = up, -down, 0
    more.usWinAscent, more.usWinDescent = up, down
    gsub = font["GSUB"].table
    lookups = {i for f in gsub.FeatureList.FeatureRecord if f.FeatureTag == "tnum" for i in f.Feature.LookupListIndex}
    even = {}
    for i in lookups:
        for s in gsub.LookupList.Lookup[i].SubTable:
            even |= getattr(s, "ExtSubTable", s).mapping
    for table in font["cmap"].tables:
        for digit in map(ord, "0123456789"):
            if digit in table.cmap:
                table.cmap[digit] = even.get(table.cmap[digit], table.cmap[digit])


def make(path, style):
    weight, size, width, is_small = STYLES[style]
    font = instancer.instantiateVariableFont(TTFont(path), {"opsz": size, "wdth": width, "wght": weight})
    if is_small:
        small(font)
    want = subset.Options(layout_features=["kern", "mark", "mkmk", "ccmp", "liga"], name_IDs=["*"], notdef_outline=True)
    cut = subset.Subsetter(want)
    cut.populate(unicodes=KEEP)
    cut.subset(font)
    family = "Bricolage Grotesque"
    for number, name in {1: f"{family} {style}", 2: "Regular", 3: f"{family} {style}, for Mayhaps", 4: f"{family} {style}", 6: f"BricolageGrotesque-{style}", 16: family, 17: style}.items():
        font["name"].setName(name, number, 3, 1, 0x409)
    # one family: Windows goes by these to tell them apart
    font["OS/2"].usWeightClass = {"ExtraBold": 800, "SemiBold": 600, "Medium": 500}[style]
    font["OS/2"].usWidthClass = 5
    table = KernTable_format_0()
    table.version, table.coverage, table.kernTable = 0, 1, kerning(font)
    font["kern"] = newTable("kern")
    font["kern"].version, font["kern"].kernTables = 0, [table]
    out = OUT / f"BricolageGrotesque-{style}.ttf"
    font.save(out)
    print(f"{out.name}: {out.stat().st_size:,} bytes, {len(font.getGlyphOrder())} glyphs, {len(table.kernTable)} pairs")


for style in STYLES:
    make(sys.argv[1], style)
