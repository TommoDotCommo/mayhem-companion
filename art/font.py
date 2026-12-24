"""Makes the font for titles and numbers: the banner's Bricolage Grotesque, in the one weight the app uses.

    pip install fonttools
    python art/font.py BricolageGrotesque.ttf

egui only knows the old `kern` table, so the pairs that matter are copied into one."""
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0
from fontTools.varLib import instancer

OUT = Path(__file__).parent.parent / "assets/fonts/BricolageGrotesque-ExtraBold.ttf"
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


def main(path):
    font = instancer.instantiateVariableFont(TTFont(path), {"opsz": 30, "wdth": 100, "wght": 800})
    want = subset.Options(layout_features=["kern", "mark", "mkmk", "ccmp", "liga"], name_IDs=["*"], notdef_outline=True)
    cut = subset.Subsetter(want)
    cut.populate(unicodes=KEEP)
    cut.subset(font)
    family, style = "Bricolage Grotesque", "ExtraBold"
    for number, name in {1: f"{family} {style}", 2: "Regular", 3: f"{family} {style}, for Mayhaps", 4: f"{family} {style}", 6: f"BricolageGrotesque-{style}", 16: family, 17: style}.items():
        font["name"].setName(name, number, 3, 1, 0x409)
    font["OS/2"].usWeightClass = 800
    table = KernTable_format_0()
    table.version, table.coverage, table.kernTable = 0, 1, kerning(font)
    font["kern"] = newTable("kern")
    font["kern"].version, font["kern"].kernTables = 0, [table]
    font.save(OUT)
    print(f"{OUT.name}: {OUT.stat().st_size:,} bytes, {len(font.getGlyphOrder())} glyphs, {len(table.kernTable)} pairs")


main(sys.argv[1])
