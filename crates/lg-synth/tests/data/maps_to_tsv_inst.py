#!/usr/bin/env python3
"""Turn the verified R9 maps of Logic's instruments and MIDI FX into a TSV (as maps_to_tsv_a.py):
usage: maps_to_tsv_inst.py inst|midifx OUT.tsv
Lines: P<TAB>plugin<TAB>block_len<TAB>idx:val,...   (unmapped floats' defaults)
       T<TAB>plugin<TAB>idx<TAB>parameter<TAB>kind<TAB>start<TAB>nudged<TAB>shown   (tied rows)
       U<TAB>plugin<TAB>parameter<TAB>reason   (untied rows)
The plug-in column is the name Studio builds the stand-in by."""
import re, sys, os
P = os.path.expanduser('~/research-private/plugins/maps-R9')
INST = {"Vintage Electric Piano": "VINTAGE-ELECTRIC-PIANO", "Ultrabeat": "ULTRABEAT-DRUM-MACHINE", "ES1": "ES1-SYNTHESIZER-1",
        "ES2": "ES2-SYNTHESIZER-2", "EFM1": "EFM1-FM-SYNTH", "ES E": "ES-E-ENSEMBLE-SYNTH", "ES M": "ES-M-MONOPHONIC-SYNTH",
        "ES P": "ES-P-POLYPHONIC-SYNTH", "EVOC 20 PolySynth": "EVOC-20-PS-VOCODER-SYNTH", "Sculpture": "SCULPTURE-MODELING-SYNTH",
        "Vintage B3 Organ": "VINTAGE-B3-ORGAN", "Vintage Clav": "VINTAGE-CLAV", "Vintage Mellotron": "VINTAGE-MELLOTRON",
        "Studio Piano": "STUDIO-PIANO", "Studio Strings": "STUDIO-STRINGS", "Studio Horns": "STUDIO-HORNS", "Studio Bass": "STUDIO-BASS",
        "Retro Synth": "RETRO-SYNTH", "Klopfgeist": "KLOPFGEIST", "Drum Synth": "DRUM-SYNTH", "Test Oscillator": "TEST-OSCILLATOR"}
MIDIFX = {n: n.upper().replace(' ', '-') for n in ["Arpeggiator", "Chord Trigger", "Modifier", "Modulator", "Note Repeater",
          "Randomizer", "Transposer", "Velocity Processor"]}
num = r'[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?'
out = []
for n, stem in (INST if sys.argv[1] == 'inst' else MIDIFX).items():
    lines = open(f'{P}/{stem}-PARAM-MAP.txt').read().splitlines()
    m = re.search(r'block has (\d+) floats', lines[0]); blen = int(m.group(1)) if m else 0
    seen = set()
    # (of rows sharing a float, the one whose nudge was its own, not a "(new value)" re-read)
    own = {int(x.group(1)) for x in (re.match(r'\s+(\d+)\s+.*V (?:slider|toggle|pop-up)(?!\(new value\))', l) for l in lines[3:]) if x}
    for l in lines[3:]:
        if l.startswith('Unmapped floats'):
            out.append(f'P\t{n}\t{blen}\t' + ','.join(l.split(':', 1)[1].split()))
            continue
        mm = re.match(r'\s+(\d+)\s+(.+?)\s{2,}(.+?)\s+V (slider|toggle|pop-up)(.*)$', l)
        if mm:
            idx, name, shown, kind, ev = int(mm.group(1)), mm.group(2), mm.group(3), mm.group(4), mm.group(5)
            if idx in seen or (ev.startswith('(new value)') and idx in own):
                out.append(f'U\t{n}\t{name}\tshares float {idx}'); continue
            seen.add(idx)
            e = re.search(rf'({num})\s*->\s*({num})', ev)
            if not e:
                out.append(f'U\t{n}\t{name}\tno values in evidence'); continue
            out.append(f'T\t{n}\t{idx}\t{name}\t{kind}\t{e.group(1)}\t{e.group(2)}\t{shown}')
        elif l.strip():
            mu = re.match(r'\s+(.+?)\s{2,}(.+?)\s{2,}(.+)$', l)
            if mu: out.append(f'U\t{n}\t{mu.group(1)}\t{mu.group(3)[:90]}')
open(sys.argv[2], 'w').write('\n'.join(out) + '\n')
