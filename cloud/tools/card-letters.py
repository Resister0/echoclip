# Makes site/card-letters.bin: the site's letters (Host Grotesk 500, 96 px), the top bar's logo and Lasso's big rope as plain pixels, for the
# strips on Discord cards (src/namestrip.js, src/lassocard.js), because the server has no font engine. Run again after a change of the font or the logo: python3 tools/card-letters.py
# gzip of: 4 bytes length of the list, the list as JSON, then the pixels it points into.
import gzip, io, json, os, struct
import numpy as np
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from PIL import Image, ImageFont
here = os.path.dirname(os.path.abspath(__file__)); SIZE = 96; LOGO = 131
f = TTFont(here + "/../site/fonts/host-grotesk.woff2"); f.flavor = None
b = io.BytesIO(); instantiateVariableFont(f, {"wght": 500}).save(b); b.seek(0)
font = ImageFont.truetype(b, SIZE); px = b""; letters = {}
for code in sorted(f.getBestCmap()):
    if 0x300 <= code < 0x370: continue
    c = chr(code); m, (x, y) = font.getmask2(c, mode="L", anchor="ls"); w, h = m.size
    letters[c] = [round(font.getlength(c), 2), x, y, w, h, len(px)]; px += bytes(m)
logo = Image.open(here + "/../site/echo-card.png").convert("RGBA").resize((LOGO, LOGO), Image.LANCZOS)
# Lasso's icon (the paths of its lasso.svg) in a box of 352 px, cut to what the strip shows of it: how much of each pixel the line covers
def rope(box=352, w=340, h=220, up=68, thick=1.5):
    def cubic(a, b, c, d):
        t = np.linspace(0, 1, 400)[:, None]; a, b, c, d = map(np.array, (a, b, c, d))
        return a * (1 - t) ** 3 + 3 * b * t * (1 - t) ** 2 + 3 * c * t * t * (1 - t) + d * t ** 3
    loop = np.vstack([cubic((5, 6.5), (7, 3.5), (17.5, 3), (19, 7.5)), cubic((19, 7.5), (20.5, 12), (14, 16), (9, 15)), cubic((9, 15), (4, 14), (3, 9.5), (5, 6.5))])
    run = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(loop, axis=0).T))])
    dots = np.vstack([loop[run % 5.6 <= 3], cubic((9.5, 15), (9, 17), (10, 19), (12, 20.5))])   # dashes of 3, gaps of 2.6
    y, x = np.mgrid[0:h, 0:w]; at = np.stack([(x + 0.5) * 24 / box, (y + up + 0.5) * 24 / box], -1).reshape(-1, 2)
    far = np.concatenate([np.sqrt(((part[:, None] - dots) ** 2).sum(-1)).min(1) for part in np.array_split(at, 200)])
    return w, h, (np.clip((thick / 2 - far) * box / 24 + 0.5, 0, 1) * 255).astype(np.uint8).tobytes()
rw, rh, rpx = rope()
head = json.dumps({"size": SIZE, "cap": -letters["H"][2], "letters": letters, "logo": [LOGO, len(px)], "lasso": [rw, rh, len(px) + LOGO * LOGO * 4]}, ensure_ascii=False, separators=(",", ":")).encode()
out = gzip.compress(struct.pack(">I", len(head)) + head + px + logo.tobytes() + rpx, 9, mtime=0)
open(here + "/../site/card-letters.bin", "wb").write(out); print(len(letters), "letters,", len(out), "bytes, cap", -letters["H"][2], "logo", logo.size)
