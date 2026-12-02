#!/usr/bin/env python3
"""Packs every nation's flag (assets/flagpng/<f>.png, in nations.json order) into assets/flags.bin for the
native core (division counters): b'FLG1', u16 cell w, u16 cell h, u16 count, zlib(count x w*h RGBA).
A nation without a flag gets a transparent cell (its counter keeps the plain colour)."""
import json, os, struct, sys, zlib
from PIL import Image
A = sys.argv[1] if len(sys.argv) > 1 else 'geo/src/main/assets'
W, H = 30, 20
n = json.load(open(f'{A}/nations.json'))
out = bytearray()
have = 0
for x in n:
    p = f"{A}/flagpng/{x.get('f') or x.get('iso')}.png"
    if x.get('f') and os.path.exists(p):
        im = Image.open(p).convert('RGBA').resize((W, H), Image.LANCZOS)
        out += im.tobytes()
        have += 1
    else:
        out += bytes(W * H * 4)
open(f'{A}/flags.bin', 'wb').write(b'FLG1' + struct.pack('<HHH', W, H, len(n)) + zlib.compress(bytes(out), 9))
print('flags', have, 'of', len(n), os.path.getsize(f'{A}/flags.bin'))
