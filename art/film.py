"""Makes a folder of pictures into one that moves, for the README.

    python art/film.py <folder> <out.webp> <pictures a second> [left,top,right,bottom]

It needs Pillow.
"""
import sys
from pathlib import Path

from PIL import Image

folder, out, rate, *box = sys.argv[1:]
film = [Image.open(p).convert("RGB") for p in sorted(Path(folder).glob("*.png"))]
if box:
    film = [i.crop(tuple(map(int, box[0].split(",")))) for i in film]
# without whole pictures in between, which make it half as big again
film[0].save(out, save_all=True, append_images=film[1:], duration=round(1000 / float(rate)), loop=0, quality=72, method=6, kmin=0, kmax=0)
print(out, film[0].size, len(film), Path(out).stat().st_size // 1024, "KB")
