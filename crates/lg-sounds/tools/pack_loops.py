# Writes indexes + credits, builds bramble-sounds-2.tar (v1 instruments + core loops) and bramble-loops-1.tar.
import json, os, sys, subprocess, shutil, hashlib, collections
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from build_loops import CORE, PACK, RAW, B, write_index
REPO = os.path.expanduser('~/CascadeProjects/st-fin-b/logic-linux/crates/lg-sounds')
small = json.load(open(f'{RAW}/rows_small.json')); samp = json.load(open(f'{RAW}/rows_samples.json'))
fs, cred = json.load(open(f'{RAW}/rows_fs.json'))
ok = lambda d, r: os.path.exists(f"{d}/{r['file']}")
for r in fs + samp:
    if not os.path.exists(f"{CORE}/{r['file']}") and os.path.exists(f"{PACK}/{r['file']}"):
        os.makedirs(os.path.dirname(f"{CORE}/{r['file']}"), exist_ok=True); shutil.move(f"{PACK}/{r['file']}", f"{CORE}/{r['file']}")
core = [r for r in small + fs + samp if ok(CORE, r)]
pack = []
write_index(CORE, core)
done = {r['source'].split()[1] for r in core + pack if r['source'].startswith('Freesound ')}
lines = ['# Bramble Loops: Freesound credits', '', 'Loops from the Freesound Loop Dataset (FSL10K, Zenodo record 3967852, dataset CC-BY 4.0;',
         'Ramires et al., "The Freesound Loop Dataset and Annotated Mixtures", ISMIR 2020). Each loop keeps its',
         "author's licence below (CC0 1.0 or CC-BY 3.0 only; CC-BY-NC and Sampling+ loops were left out).",
         'Changes: converted to 16-bit FLAC, metadata removed, renamed; tempo, key and tags added to loops.tsv.', '',
         '| Loop | Author | Freesound | Licence |', '|---|---|---|---|']
for k, name, user, lic, url, c in sorted(cred, key=lambda x: (x[2].lower(), int(x[0]))):
    if k in done: lines.append(f"| {name.replace('|', '/')} | {user} | https://freesound.org/s/{k}/ | [{lic}]({url}) |")
open(f'{REPO}/LOOP-CREDITS.md', 'w').write('\n'.join(lines) + '\n')
for d in (CORE,): shutil.copy(f'{REPO}/LOOP-CREDITS.md', f'{d}/CREDITS.md')
os.makedirs(f'{B}/dist', exist_ok=True)
def tar(out, args):
    subprocess.run(['tar', '--sort=name', '--owner=0', '--group=0', '--numeric-owner', '--mtime=2026-11-24', '-cf', out] + args, check=True)
    h = hashlib.sha256(open(out, 'rb').read()).hexdigest(); print(out, os.path.getsize(out), h); return h
snd = os.path.expanduser('~/.local/share/bramble-studio/sounds')
out = f'{B}/dist/bramble-sounds-2.tar'
base = ['--sort=name', '--owner=0', '--group=0', '--numeric-owner', '--mtime=2026-11-24']
subprocess.run(['tar'] + base + ['-cf', out, '--transform', 's,^sounds,bramble-sounds-2,', '-C', os.path.dirname(snd), '--exclude=sounds/VERSION', '--exclude=sounds/loops', 'sounds', '--transform', 's,^v2,bramble-sounds-2,', '-C', f'{B}/dist', 'v2/VERSION'], check=True)
# (the loops appended and removed from the staging folder as they go: the disk stays above 15 GB)
subprocess.run(['tar'] + base + ['-rf', out, '--remove-files', '--transform', 's,^core,bramble-sounds-2,', '-C', os.path.dirname(os.path.dirname(CORE)), 'core/loops'], check=True)
h2 = hashlib.sha256(open(out, 'rb').read()).hexdigest(); print(out, os.path.getsize(out), h2)
h1 = ''
c = collections.Counter(r['source'].split(' (')[0].split(' by ')[0].split(' 1')[0] if not r['source'].startswith('Freesound') else 'Freesound' for r in core + pack)
print('core rows', len(core), 'pack rows', len(pack), dict(collections.Counter(r['pack'] for r in core)), dict(collections.Counter(r['pack'] for r in pack)))
json.dump({'sounds2': h2, 'loops1': h1}, open(f'{B}/dist/sha.json', 'w'))
