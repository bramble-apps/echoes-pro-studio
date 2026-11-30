#!/usr/bin/env python3
"""Builds crates/lg-core/data/drummer-presets.tsv from the research's drummer-preset-values.tsv
(folder, preset, key, value rows): one line per preset, `folder<TAB>preset<TAB>key=value;...`
with the numeric parameters only (integral floats as integers, 6 places trimmed)."""
import sys, os, collections
src = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/research-private/session-players/drummer-preset-values.tsv")
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates/lg-core/data/drummer-presets.tsv")
pr = collections.OrderedDict()
for l in list(open(src))[1:]:
    f, p, k, v = l.rstrip("\n").split("\t")
    pr.setdefault((f, p), []).append((k, v))
def num(v):
    try:
        x = float(v)
    except ValueError:
        return None
    return str(int(x)) if x == int(x) else ("%.6f" % x).rstrip("0")
with open(out, "w") as o:
    for (f, p), kv in sorted(pr.items()):
        ps = [f"{k}={n}" for k, v in sorted(kv) if k[0] != "/" and (n := num(v)) is not None]
        o.write(f"{f}\t{p}\t{';'.join(ps)}\n")
