#!/usr/bin/env python3
"""Hybrid Logic packages for bisecting with Logic: what in a Studio save makes Logic show it
differently from Logic's own save of the same song.

    bisect_logicx.py LOGIC.logicx STUDIO.logicx OUT_DIR PREFIX [STRIP_NAME ...]

LOGIC is Logic's own package (e.g. its conversion of a GarageBand song), STUDIO is Studio's
save of the same song. Writes OUT_DIR/PREFIX-<variant>.logicx packages and appends one row
per variant to OUT_DIR/VARIANTS.tsv (variant, base package, what is swapped in).

Variants (x, y: the two packages unchanged, as controls; the ProjectData container: lg-core chunks.rs; chunk tags byte-reversed on disk):
  a  Logic's package, Studio's ProjectData
  b  Studio's package, Logic's ProjectData
  c  Studio's ProjectData with Logic's AuCO + AuCU chunks (all channel strips and plug-ins)
  d  Studio's ProjectData with Logic's AuCO + AuCU + Envi chunks (strips with their objects)
  e  Studio's ProjectData with Logic's Trak + MSeq + EvSq chunks (track lists, sequences)
  f  Studio's ProjectData with Logic's Song + SngO chunks
  g  Studio's package with Logic's other files (MetaData.plist, DisplayState*, WindowImage,
     Resources/ProjectInformation.plist)
  s-NAME  Studio's ProjectData with Logic's strip NAME (its AuCO and the AuCU chunks after it,
     header channel rewritten to Studio's) - one per STRIP_NAME
  r-NAME  Logic's ProjectData with Studio's strip NAME (the other way round)
The packages keep their Media. Nothing here is song-specific.
"""
import os
import shutil
import struct
import sys

HEADER = 24


def walk(data):
    out = []
    p = HEADER
    while p < len(data):
        n = struct.unpack_from('<Q', data, p + 28)[0]
        out.append(data[p:p + 36 + n])
        p += 36 + n
    if p != len(data):
        raise SystemExit('not a ProjectData walk')
    return out


def tag(c):
    return c[:4][::-1].decode('latin1')


def build(head, chunks):
    body = b''.join(chunks)
    h = bytearray(head[:HEADER])
    h[0x10:0x14] = struct.pack('<I', len(body))
    return bytes(h) + body


def swap_tags(studio, logic, tags):
    """Studio's chunks of `tags` out, Logic's (in its order) in where Studio's first was."""
    s, l = walk(studio), walk(logic)
    first = next((i for i, c in enumerate(s) if tag(c) in tags), len(s))
    kept = [c for i, c in enumerate(s) if tag(c) not in tags]
    at = sum(1 for i in range(first) if tag(s[i]) not in tags)
    ins = [c for c in l if tag(c) in tags]
    return build(studio, kept[:at] + ins + kept[at:])


def strip_block(chunks, name):
    """(start, end) of the strip named `name` (AuCO name @0x61) and its AuCU chunks."""
    for i, c in enumerate(chunks):
        if tag(c) == 'AuCO' and len(c) > 0x70 and c[0x61:0x70].split(b'\0')[0] == name:
            j = i + 1
            while j < len(chunks) and tag(chunks[j]) == 'AuCU':
                j += 1
            return i, j
    return None


def swap_strip(into, frm, name):
    a, b = walk(into), walk(frm)
    ta, tb = strip_block(a, name), strip_block(b, name)
    if not ta or not tb:
        return None
    ch = a[ta[0]][12:16]
    block = []
    for c in b[tb[0]:tb[1]]:
        c = bytearray(c)
        c[12:16] = ch
        block.append(bytes(c))
    return build(into, a[:ta[0]] + block + a[ta[1]:])


def copy_pkg(src, dst):
    if os.path.exists(dst):
        shutil.rmtree(dst)
    shutil.copytree(src, dst, symlinks=True)


def pd(pkg):
    return os.path.join(pkg, 'Alternatives', '000', 'ProjectData')


def main():
    if len(sys.argv) < 5:
        raise SystemExit(__doc__)
    logic, studio, out, prefix = sys.argv[1:5]
    strips = [n.encode() for n in sys.argv[5:]]
    os.makedirs(out, exist_ok=True)
    L, S = open(pd(logic), 'rb').read(), open(pd(studio), 'rb').read()
    rows = []

    def make(v, base, data, what, extra=None):
        dst = os.path.join(out, f'{prefix}-{v}.logicx')
        copy_pkg(base, dst)
        if extra:
            extra(dst)
        if data is not None:
            open(pd(dst), 'wb').write(data)
        rows.append((os.path.basename(dst), 'Logic' if base == logic else 'Studio', what))

    make('x', logic, None, "control: Logic's package unchanged")
    make('y', studio, None, "control: Studio's package unchanged")
    make('a', logic, S, "Logic's package, Studio's ProjectData")
    make('b', studio, L, "Studio's package, Logic's ProjectData")
    make('c', studio, swap_tags(S, L, {'AuCO', 'AuCU'}), "Studio's ProjectData, Logic's AuCO+AuCU (all strips, plug-ins)")
    make('d', studio, swap_tags(S, L, {'AuCO', 'AuCU', 'Envi'}), "Studio's ProjectData, Logic's AuCO+AuCU+Envi")
    make('e', studio, swap_tags(S, L, {'Trak', 'MSeq', 'EvSq'}), "Studio's ProjectData, Logic's Trak+MSeq+EvSq")
    make('f', studio, swap_tags(S, L, {'Song', 'SngO'}), "Studio's ProjectData, Logic's Song+SngO")

    def others(dst):
        for rel in ['Alternatives/000/MetaData.plist', 'Alternatives/000/DisplayState.plist', 'Alternatives/000/DisplayStateArchive', 'Alternatives/000/WindowImage.jpg', 'Resources/ProjectInformation.plist']:
            src = os.path.join(logic, rel)
            if os.path.exists(src):
                shutil.copy2(src, os.path.join(dst, rel))

    make('g', studio, None, "Studio's package, Logic's MetaData/DisplayState/WindowImage/ProjectInformation", others)
    for n in strips:
        safe = n.decode().replace(' ', '_')
        d = swap_strip(S, L, n)
        if d:
            make(f's-{safe}', studio, d, f"Studio's ProjectData, Logic's strip {n.decode()} (AuCO + its AuCU)")
        d = swap_strip(L, S, n)
        if d:
            make(f'r-{safe}', logic, d, f"Logic's ProjectData, Studio's strip {n.decode()} (AuCO + its AuCU)")
    tsv = os.path.join(out, 'VARIANTS.tsv')
    new = not os.path.exists(tsv)
    with open(tsv, 'a') as f:
        if new:
            f.write('package\tbase\tswapped in\n')
        for r in rows:
            f.write('\t'.join(r) + '\n')
    for r in rows:
        print('\t'.join(r))


if __name__ == '__main__':
    main()
