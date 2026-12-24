"""Makes every picture of the furry m from the model in creature.py. See "The art" in docs/building.md.

    python art/make.py                      everything, about 10 minutes
    python art/make.py tiles icons          only some of it, in this order: faces letters tiles banner, then app icons docs

The first four render into target/art. The other three put the results where they're used."""
import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / "target" / "art"

FACE = 320  # pixels across a face in the app's sheet
MOODS = 17  # from nay to aye; after those comes the sleeping one
COLUMNS = 6
WORD = (101.5, -1.0, 384.5, 133.0)  # left, top, width and height of the letters after the m
DENSITY = 2.4  # their pixels for each of those
BANNER = (241.0, 87.0, 620.0)  # the middle and the width of the picture with the whole word
INK = (0x2A, 0x0F, 0x5C)
YELLOW = (0xFF, 0xC8, 0x14)
TAGLINE = "Your ARAM: Mayhem sidekick"  # as in src/face.rs


def faces():
    import creature as c

    left, top, across = c.FRAME
    for i in range(MOODS + 1):
        c.begin(FACE, FACE, across, (left + across / 2, top + across / 2))
        asleep = i == MOODS
        c.creature(i / (MOODS - 1), None, asleep, c.GREY if asleep else c.VIOLET, 0.7)
        c.render(WORK / f"face-{i:02}.png")
        c.render_eyes(WORK / f"eyes-{i:02}.png")


def letters():
    import creature as c

    left, top, wide, high = WORD
    c.begin(round(wide * DENSITY), round(high * DENSITY), wide, (left + wide / 2, top + high / 2))
    print("the letters end at", c.letters(density=0.7))
    c.render(WORK / "letters.png")


def tiles():
    import creature as c

    for name, middle, across, wall, how in (
        ("awake", (50, 50.5), 124, c.YELLOW, {}),
        ("awake-tiny", (50, 50), 112, c.YELLOW, dict(c=c.TINY, look=(0.5, -0.03, 0.86))),
        ("asleep", (50, 60), 124, c.SLATE, dict(asleep=True, colors=c.GREY)),
        ("asleep-tiny", (50, 59.5), 112, c.SLATE, dict(asleep=True, colors=c.GREY, c=c.TINY)),
    ):
        size = 384 if "tiny" in name else 768
        c.begin(size, size, across, middle, wall=wall)
        c.creature(**how)
        c.render(WORK / f"tile-{name}.png")


def banner():
    import creature as c

    x, y, across = BANNER
    c.begin(2560, 1280, across, (x, y), wall=c.YELLOW)
    c.creature()
    c.letters()
    c.render(WORK / "banner.png")


# ---------------------------------------------------------------- where it goes

def split(picture):
    """Colors for a JPEG and how solid they are. Colors carry on past the edge, so it doesn't darken."""
    import numpy as np
    from PIL import Image
    from scipy.ndimage import gaussian_filter

    p = np.asarray(picture.convert("RGBA")).astype(float)
    color, solid = p[..., :3], p[..., 3:] / 255
    near = np.average(color.reshape(-1, 3), axis=0, weights=solid.reshape(-1))
    for r in (24, 8, 3):
        there = gaussian_filter(solid, (r, r, 0))
        near = np.where(there > 0.02, gaussian_filter(color * solid, (r, r, 0)) / np.maximum(there, 0.02), near)
    part = np.minimum(solid * 2, 1)
    return Image.fromarray((color * part + near * (1 - part)).round().clip(0, 255).astype("uint8")), picture.convert("RGBA").getchannel("A")


def app():
    """The faces and the letters, as src/face.rs reads them: colors in a JPEG, and in a PNG how solid each
    pixel is and how much of it is eye."""
    from PIL import Image

    rows = -(-(MOODS + 1) // COLUMNS)
    faces_ = Image.new("RGBA", (COLUMNS * FACE, rows * FACE))
    eyes = Image.new("L", faces_.size)
    for i in range(MOODS + 1):
        at = (i % COLUMNS * FACE, i // COLUMNS * FACE)
        faces_.paste(Image.open(WORK / f"face-{i:02}.png"), at)
        seen = Image.open(WORK / f"eyes-{i:02}.png").convert("RGB").getchannel("R")
        eyes.paste(seen.point(lambda v: v if v > 3 else 0), at)  # Blender's black has some noise in it
    for name, picture, more in (("faces", faces_, eyes), ("letters", Image.open(WORK / "letters.png"), None)):
        color, solid = split(picture)
        color.save(ROOT / "assets" / f"{name}.jpg", quality=80, subsampling=0, optimize=True)
        (Image.merge("LA", (more, solid)) if more else solid).save(ROOT / "assets" / f"{name}.png", optimize=True)


def tile(picture, size):
    """Cut out with round corners."""
    from PIL import Image, ImageDraw

    fine = 8
    corners = Image.new("L", (size * fine, size * fine))
    ImageDraw.Draw(corners).rounded_rectangle((0, 0, size * fine - 1, size * fine - 1), size * fine * 0.225, fill=255)
    out = picture.convert("RGB").resize((size, size), Image.LANCZOS)
    out.putalpha(corners.resize((size, size), Image.LANCZOS))
    return out


def icons():
    from PIL import Image

    # the sleeping one is only ever in the tray
    for name, state, sizes in (("app", "awake", (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)), ("dormant", "asleep", (16, 20, 24, 32, 40, 48, 64))):
        big, tiny = Image.open(WORK / f"tile-{state}.png"), Image.open(WORK / f"tile-{state}-tiny.png")
        frames = [tile(tiny if s < 40 else big, s) for s in sizes]
        frames[-1].save(ROOT / "assets" / f"{name}.ico", sizes=[f.size for f in frames], append_images=frames[:-1])


def sticker(font, wide):
    """The tagline on a label, stuck on a little crooked."""
    from PIL import Image, ImageDraw, ImageFont

    def bold(size):
        f = ImageFont.truetype(font, size)
        f.set_variation_by_axes([{b"Optical size": 96, b"Weight": 800, b"Width": 100}[a["name"]] for a in f.get_variation_axes()])
        return f

    fine = 4  # drawn this much bigger, so its slanted edges are smooth
    face = bold(100 * wide * fine * 0.905 / bold(100).getlength(TAGLINE))
    out = Image.new("RGBA", (round(wide * fine), round(face.size * 1.72)))
    draw = ImageDraw.Draw(out)
    draw.rounded_rectangle((0, 0, out.width - 1, out.height - 1), face.size * 0.4, fill=INK)
    draw.text((out.width / 2, out.height * 0.485), TAGLINE, YELLOW, face, anchor="mm")
    out = out.rotate(3, Image.BICUBIC, expand=True)
    return out.resize((out.width // fine, out.height // fine), Image.LANCZOS)


def docs(font):
    """The README's banner, and the picture GitHub shows with a link to the repository."""
    from PIL import Image, ImageFilter

    wall = Image.open(WORK / "banner.png").convert("RGB")
    scale = wall.width / BANNER[2]
    label = sticker(font, 350 * scale)
    x, y = round((wall.width - label.width) / 2), round(wall.height / 2 + (150 - BANNER[1]) * scale - label.height / 2)
    shadow = Image.new("L", wall.size)
    shadow.paste(label.getchannel("A").point(lambda v: v * 0.5), (x + round(1.5 * scale), y + round(2.5 * scale)))
    wall.paste((120, 62, 0), mask=shadow.filter(ImageFilter.GaussianBlur(1.6 * scale)))
    wall.paste(label, (x, y), label)
    wall.resize((1280, 640), Image.LANCZOS).save(ROOT / "docs/pictures/social.png", optimize=True)
    top, low = (round(wall.height / 2 + (at - BANNER[1]) * scale) for at in (-27, 200))
    wide = wall.crop((0, top, wall.width, low))
    wide.resize((1600, round(1600 * wide.height / wide.width)), Image.LANCZOS).save(ROOT / "docs/pictures/mayhaps.webp", quality=88, method=6)


if __name__ == "__main__":
    steps = ["faces", "letters", "tiles", "banner", "app", "icons", "docs"]
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("steps", nargs="*", help=" ".join(steps))
    a.add_argument("--font", default="BricolageGrotesque.ttf", help="Bricolage Grotesque, the variable one from Google Fonts")
    o = a.parse_args()
    if set(o.steps) - set(steps):
        sys.exit("The steps are: " + " ".join(steps))
    WORK.mkdir(parents=True, exist_ok=True)
    for step in [s for s in steps if s in (o.steps or steps)]:
        print("--", step, flush=True)
        docs(o.font) if step == "docs" else globals()[step]()
