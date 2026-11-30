# Builds Bramble Loops (core + optional pack) from free sources. Run: python3 -I build.py <stage>
import sys, os, json, csv, re, io, zipfile, subprocess, urllib.request, collections, concurrent.futures as cf
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rzip_http as rzip
B = os.path.expanduser('~/CascadeProjects/loop-sources')
RAW, CORE, PACK = f'{B}/raw', f'{B}/out/core/loops', f'{B}/out/pack/bramble-loops-1'
FSL = 'https://zenodo.org/records/3967852/files/FSL10K.zip?download=1'
CORE_FS = 200

def flac(data, dst):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    r = subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', 'pipe:0', '-map_metadata', '-1', '-c:a', 'libvorbis', '-b:a', '144k', dst], input=data, capture_output=True)
    if r.returncode:
        r = subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', 'pipe:0', '-map_metadata', '-1', '-c:a', 'libvorbis', '-q:a', '4', dst], input=data, capture_output=True)
    if r.returncode: print('ffmpeg fail', dst, r.stderr[:200]); return False
    return True

def dur(path):
    r = subprocess.run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', path], capture_output=True, text=True)
    try: return float(r.stdout.strip())
    except: return 0.0

def est_tempo(s):
    best = None
    for bars in (1, 2, 4, 8, 16):
        bpm = bars * 240 / s
        if 70 <= bpm <= 180 and (best is None or abs(bpm - 110) < abs(best[0] - 110)): best = (bpm, bars)
    return best

def safe(s): return re.sub(r'[^A-Za-z0-9 _.-]+', '', s).strip().replace(' ', '_')[:60] or 'loop'

ROW = ['file', 'name', 'kind', 'bpm', 'key', 'bars', 'tags', 'pack', 'source']
def write_index(d, rows):
    with open(f'{d}/loops.tsv', 'w', newline='') as f:
        w = csv.writer(f, delimiter='\t', lineterminator='\n'); w.writerow(ROW)
        for r in rows: w.writerow([str(r.get(k, '')).replace('\t', ' ').replace('\n', ' ') for k in ROW])

def groove():
    zp = f'{RAW}/groove/groove-midionly.zip'
    if not os.path.exists(zp):
        os.makedirs(f'{RAW}/groove', exist_ok=True)
        urllib.request.urlretrieve('https://storage.googleapis.com/magentadata/datasets/groove/groove-v1.0.0-midionly.zip', zp)
    z = zipfile.ZipFile(zp); rows = []
    info = list(csv.DictReader(io.TextIOWrapper(z.open('groove/info.csv'))))
    n = collections.Counter()
    for r in info:
        if r['time_signature'] != '4-4': continue
        style = r['style'].split('/')[0]; sub = r['style'].split('/')[1] if '/' in r['style'] else ''
        bpm = float(r['bpm']); kind = 'Fill' if r['beat_type'] == 'fill' else 'Beat'
        key = (style, kind); n[key] += 1
        g = style.replace('neworleans', 'New Orleans').replace('afrocuban', 'Afro-Cuban').replace('hiphop', 'Hip Hop').replace('afrobeat', 'Afrobeat').replace('middleeastern', 'Middle Eastern').replace('dance', 'Dance').title() if style.islower() else style
        name = f"{g} {kind} {n[key]:02d} ({r['drummer'].replace('drummer', 'Drummer ')})"
        rel = f"groove/{safe(style)}/{safe(name)}.mid"
        os.makedirs(f'{CORE}/{os.path.dirname(rel)}', exist_ok=True)
        open(f'{CORE}/{rel}', 'wb').write(z.read('groove/' + r['midi_filename']))
        bars = max(1, round(float(r['duration']) * bpm / 240))
        genre = {'neworleans': 'Jazz', 'afrocuban': 'Latin', 'latin': 'Latin', 'hiphop': 'Hip Hop', 'dance': 'Electronic', 'afrobeat': 'World', 'middleeastern': 'World', 'gospel': 'Soul', 'blues': 'Rock', 'highlife': 'World'}.get(style, style.title())
        tags = ['Drums', 'Drum Kit', 'Acoustic', genre, 'Fill' if kind == 'Fill' else 'Part', 'Grooving', sub]
        rows.append(dict(file=rel, name=name, kind='loop', bpm=int(bpm), key='', bars=bars, tags=';'.join(t for t in tags if t), pack='Groove MIDI', source='Groove MIDI Dataset (Magenta, CC-BY 4.0)'))
    print('groove', len(rows)); return rows

SP = ['3d_printer', 'amen', 'amen_full', 'breakbeat', 'compus', 'drone_g_97', 'electric', 'garzul', 'industrial', 'mehackit1', 'mehackit2', 'mika', 'perc1', 'perc2', 'safari', 'tabla', 'weirdo']
SPT = {'amen': 'Drums;Drum Kit;Funk;Processed', 'amen_full': 'Drums;Drum Kit;Funk;Processed', 'breakbeat': 'Drums;Drum Kit;Hip Hop', 'tabla': 'Percussion;World;Acoustic', 'perc1': 'Percussion', 'perc2': 'Percussion', 'safari': 'Percussion;World', 'industrial': 'Drums;Electronic;Distorted', 'compus': 'Drums;Electronic', 'drone_g_97': 'Synthesizer;Soundscape;Ambient', 'garzul': 'Drums;Electronic', 'mika': 'Drums;Electronic', 'electric': 'Synthesizer;Electronic', '3d_printer': 'Sound Effects;Electronic', 'mehackit1': 'Drums;Electronic', 'mehackit2': 'Drums;Electronic', 'weirdo': 'Synthesizer;Electronic;Dissonant'}
def sonicpi():
    rows = []
    for s in SP:
        src = f'{RAW}/sonicpi/loop_{s}.flac'
        if not os.path.exists(src):
            os.makedirs(f'{RAW}/sonicpi', exist_ok=True)
            urllib.request.urlretrieve(f'https://raw.githubusercontent.com/sonic-pi-net/sonic-pi/dev/etc/samples/loop_{s}.flac', src)
        rel = f'sonicpi/{s}.ogg'; flac(open(src, 'rb').read(), f'{CORE}/{rel}')
        bpm = 97 if s == 'drone_g_97' else None; d = dur(src); bars = ''
        if bpm: bars = max(1, round(d * bpm / 240))
        else:
            e = est_tempo(d)
            if e: bpm, bars = round(e[0], 2), e[1]
        name = s.replace('_', ' ').replace('mehackit', 'Mehackit ').title()
        rows.append(dict(file=rel, name=f'{name} Loop', kind='loop', bpm=bpm or '', key='G' if s == 'drone_g_97' else '', bars=bars, tags=SPT[s], pack='Sonic Pi Loops', source='Sonic Pi sample set (CC0 1.0)'))
    print('sonicpi', len(rows)); return rows

CATS = [('Drums', ['drum', 'beat', 'break', 'kick', 'snare', 'hihat', 'hat', 'percussion', 'perc', 'groove', 'amen']), ('Bass', ['bass', 'sub', '808', 'reese']), ('Guitar', ['guitar', 'riff']), ('Piano', ['piano', 'keys', 'rhodes', 'organ']), ('Pad', ['pad', 'ambient', 'drone', 'atmosphere']), ('Vocals', ['vocal', 'voice', 'vox', 'choir']), ('Strings', ['string', 'violin', 'cello', 'orchestra']), ('Lead', ['lead', 'arp', 'melody', 'synth', 'chord', 'pluck']), ('Sound Effects', ['fx', 'noise', 'glitch', 'riser'])]
def fs_cat(m):
    words = ' '.join([m['name']] + m.get('tags', [])).lower()
    for c, ks in CATS:
        if any(re.search(r'\b' + k, words) for k in ks): return c
    return ''
GEN = {'house / techno': 'House;Techno', 'hip hop': 'Hip Hop', 'electronic': 'Electronic', 'bass music': 'Electronic', 'cinematic': 'Cinematic', 'rock': 'Rock', 'pop': 'Pop', 'jazz / funk / soul': 'Jazz;Funk;Soul', 'ambient': 'Ambient', 'funk / soul': 'Funk;Soul', 'reggae / dub': 'Reggae', 'world': 'World', 'folk / country': 'Country', 'latin': 'Latin', 'live sounds': 'Acoustic', 'classical': 'Orchestral'}
LIC = {'http://creativecommons.org/licenses/by/3.0/': 'CC-BY 3.0', 'http://creativecommons.org/publicdomain/zero/1.0/': 'CC0 1.0'}

def freesound():
    meta = json.load(open(f'{RAW}/fsl_metadata.json'))
    rzip.WANT = 32 << 20
    z = rzip.open_zip(FSL)
    genres = json.loads(z.read('parent_genres.json'))
    byid = {}
    for i in z.infolist():
        m = re.match(r'audio/wav/(\d+)_\d+\.wav\.wav$', i.filename)
        if m: byid[m.group(1)] = i
    ac = {}
    for i in z.infolist():
        m = re.match(r'ac_analysis/(\d+)_\d+_analysis\.json$', i.filename)
        if m and meta.get(m.group(1), {}).get('license') in LIC: ac[m.group(1)] = i
    sel = [k for k, v in meta.items() if v['license'] in LIC and k in byid]
    print('fs selectable', len(sel), flush=True)
    rows = []; credits = []
    pop = sorted(sel, key=lambda k: -(meta[k]['num_downloads'] * (1 + meta[k]['avg_rating'])))
    core = set(); per = collections.Counter()
    for k in pop:
        c = fs_cat(meta[k])
        if c and per[c] < CORE_FS // len(CATS) + 1 and byid[k].file_size < 3_000_000: core.add(k); per[c] += 1
        if len(core) >= CORE_FS: break
    # (the analysis files first, in their order: one pass over that part of the zip)
    acd = {}
    for k in sorted(ac, key=lambda k: ac[k].header_offset):
        try: acd[k] = json.loads(z.read(ac[k]))
        except Exception: pass
    print('analysis', len(acd), flush=True)
    jobs = []
    ex = cf.ThreadPoolExecutor(2)
    for k in sorted(sel, key=lambda k: byid[k].header_offset):
        m = meta[k]; a = {}
        a = acd.get(k, {})
        c = fs_cat(m); name = re.sub(r'\.(wav|aiff?|flac|mp3)$', '', m['name'], flags=re.I)
        name = re.sub(r'[\s_-]*\(?\b\d{2,3}\s*bpm\b\)?', '', name, flags=re.I).strip(' -_') or f'Loop {k}'
        bpm = m['annotations'].get('bpm') or a.get('tempo') or ''
        key = ''
        ton = a.get('tonality', '')
        if c not in ('Drums', 'Sound Effects', '') and a.get('tonality_confidence', 0) >= 0.6 and ton:
            r, sc = ton.split(' '); key = r + ('m' if sc == 'minor' else '')
        d = a.get('duration') or 0
        bars = max(1, round(d * float(bpm) / 240)) if bpm and d else ''
        g = ';'.join(GEN.get(x, '') for x in genres.get(k, []))
        tags = ';'.join(t for t in [c, g] + [t for t in m.get('tags', [])[:8]] if t)
        dest = CORE if k in core else PACK
        rel = f"freesound/{c or 'Other'}/{safe(name)}_{k}.ogg"
        if not os.path.exists(f'{dest}/{rel}'):
            jobs.append(ex.submit(flac, z.read(byid[k]), f'{dest}/{rel}'))
        row = dict(file=rel, name=name, kind='loop', bpm=bpm, key=key, bars=bars, tags=tags, pack='Freesound Loops', source=f"Freesound {k} by {m['username']} ({LIC[m['license']]})", core=k in core)
        rows.append(row)
        credits.append((k, m['name'], m['username'], LIC[m['license']], m['license'], k in core))
        if len(rows) % 200 == 0: print('fs', len(rows), flush=True)
    for j in jobs: j.result()
    print('freesound', len(rows), 'core', len(core)); return rows, credits

def samples():
    packs = [('cleary/samples-cello-bowed', 'Cello Bowed', 'Strings;Cello;Acoustic'), ('cleary/samples-cello-plucked', 'Cello Plucked', 'Strings;Cello;Acoustic'), ('cleary/samples-flbass', 'Fretless Bass', 'Bass;Electric Bass'), ('lannzach/sounds-wavestab', 'Wavetable Stab', 'Synthesizer;Electronic'), ('thgrund/samples-ukulele', 'Ukulele', 'Guitar;Acoustic Guitar;Acoustic'), ('tidalcycles/sounds-repetition', 'Speech', 'Vocals;Processed'), ('tidalcycles/sounds-tr808-fischer', 'TR-808', 'Drums;Electronic')]
    rows = []
    for repo, label, tags in packs:
        t = json.load(urllib.request.urlopen(f'https://api.github.com/repos/{repo}/git/trees/HEAD?recursive=1'))['tree']
        for x in t:
            p = x['path']
            if x['type'] != 'blob' or not re.search(r'\.(wav|flac|aiff?)$', p, re.I): continue
            data = urllib.request.urlopen(f'https://raw.githubusercontent.com/{repo}/HEAD/' + urllib.request.quote(p)).read()
            rel = f"samples/{safe(label)}/{safe(p.replace('/', ' ').rsplit('.', 1)[0])}.ogg"
            if flac(data, f'{PACK}/{rel}'):
                rows.append(dict(file=rel, name=f"{label} {p.rsplit('/', 1)[-1].rsplit('.', 1)[0].replace('_', ' ')}", kind='oneshot', tags=tags + ';Single', pack='Tidal Clean Samples', source=f'{repo} (CC0 1.0)'))
    print('samples', len(rows)); return rows

if __name__ == '__main__':
    os.makedirs(CORE, exist_ok=True); os.makedirs(PACK, exist_ok=True)
    st = sys.argv[1]
    if st in ('small', 'all'):
        json.dump(groove() + sonicpi(), open(f'{RAW}/rows_small.json', 'w'))
        json.dump(samples(), open(f'{RAW}/rows_samples.json', 'w'))
    if st in ('fs', 'all'):
        r, c = freesound(); json.dump([r, c], open(f'{RAW}/rows_fs.json', 'w'))
