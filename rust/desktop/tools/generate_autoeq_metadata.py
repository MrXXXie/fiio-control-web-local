"""Rebuild the public offline index and 11 target templates from pinned AutoEq MIT sources.
No headphone curve measurements, vendor website bundles, exported presets or private data.
Reads only the release-pinned GitHub paths and verifies Git blob IDs before parsing.
Run with Python 3.10+: py tools/generate_autoeq_metadata.py
"""
import argparse, bisect, csv, hashlib, io, json, math, pathlib, re
import urllib.parse, urllib.request
from collections import defaultdict

HERE = pathlib.Path(__file__).resolve().parent
BASE = '7ae0f56d53074872b028649617a22bbb4232feb7'
URL = f'https://raw.githubusercontent.com/jaakkopasanen/AutoEq/{BASE}/'
PINS = json.loads((HERE/'autoeq-index-pins.json').read_text('utf-8-sig'))
# The API lists an unknown rig (null) for these ten results. An online job
# requires a real rig value, so keep the model but do not invent a selectable rig.
UNAVAILABLE = {
    ('Kuulokenurkka', n) for n in ('Abyss AB-1266 Phi', 'Anker Soundcore Space Q45', 'Focal Bathys',
    'Sennheiser HD 600 (2020)', 'Sennheiser HD 650', 'Sennheiser HD 660S2')
} | {('freeryder05','BLON BL-03')} | {
    ('kr0mka',f'Moondrop Space Travel ({mode} mode)') for mode in ('basshead','monitor','reference')
}
def source(path, oid, cache, cache_file):
    src = cache/cache_file if cache else None
    if src and src.is_file():
        data = src.read_bytes()
    else:
        req = urllib.request.Request(URL+urllib.parse.quote(path,safe='/'), headers={'User-Agent':'FIIO-Control-Studio-metadata/2.4.0'})
        with urllib.request.urlopen(req, timeout=40) as res: data = res.read()
    found = hashlib.sha1(b'blob '+str(len(data)).encode()+b'\0'+data).hexdigest()
    if found != oid: raise ValueError(f'Pinned Git object mismatch for {path}: {found}')
    return data

def build(cache):
    lookup=defaultdict(set)
    for src,oid in PINS.items():
        data=source(f'measurements/{src}/name_index.tsv',oid,cache,f'metadata-source/{src}.tsv')
        for row in csv.DictReader(io.StringIO(data.decode('utf-8-sig')), delimiter='\t'):
            rig=row['rig']
            if rig and row['name']:lookup[row['name'],src,row['form']].add(rig)
    b=source('results/INDEX.md','c7332a43a6460d0c3bd5aaa05754c52fdf123ba1',cache,'INDEX.md')
    index={}
    for line in b.decode().splitlines():
        if not line.startswith('- '):continue
        m=re.fullmatch(r'- \[.*\]\(\./(.*)\) by .*',line)
        if not m:raise ValueError('Unexpected pinned index row')
        src,group,name=map(urllib.parse.unquote,m[1].split('/'))
        form=group.split()[-1];rig=group[:-len(form)].strip()
        choices=index.setdefault(name,[])
        if (src,name) in UNAVAILABLE:continue
        if not rig:
            options=lookup[name,src,form]
            if src in ('Headphone.com Legacy','Innerfidelity'):options={'HMS II.3'}
            # Historical feed labels the earbud fixture GRAS RA0045; the TSV
            # only names a B&K rig for this cross-rig listing. Preserve the
            # individual public API routing label, not a measurement curve.
            if (name,src,form)==('Samsung Galaxy Buds Live','HypetheSonics','earbud'):options={'GRAS RA0045'}
            # Only this result has both a whitespace-suffixed and a bare token in the upstream TSV.
            if (name,src,form)==('Beyerdynamic Custom One Pro Plus (step 3)','oratory1990','over-ear'):options={'GRAS 45BC'}
            if len(options)!=1:raise ValueError(f'Unknown or ambiguous rig: {src}, {name}')
            rig=next(iter(options))
        choices.append(dict(form=form,rig=rig,source=src))
    if len(index)!=6033 or sum(map(len,index.values()))!=8840:raise ValueError('Unexpected pinned index cardinality')
    raw=source('webapp/data/targets.json','d29565920342ab5a9a1493033a4ed1b87c9816c8',cache,'targets-source.json')
    curves={}; options=[]
    for t in json.loads(raw):
        fs=t['fr']['frequency'];ys=t['fr']['raw']
        if len(fs)!=len(ys) or any(a>=b for a,b in zip(fs,fs[1:])):raise ValueError('Invalid target keyframes')
        def at(x):
            i=min(len(fs)-2,max(0,bisect.bisect_right(fs,x)-1))
            return ys[i]+(ys[i+1]-ys[i])*math.log(x/fs[i])/math.log(fs[i+1]/fs[i])
        grid=[20*1.05**i for i in range(142)]
        zero=at(min(grid,key=lambda x:abs(x-1000)))
        curves[t['label']]=[round(at(f)-zero,3) for f in grid]
        options.append({k:t[k] for k in ('label','compatible','recommended','bassBoost')})
    if len(curves)!=11:raise ValueError('Unexpected target catalog size')
    return {'entries.json':index,'target_curves.json':curves,'targets.json':options}
if __name__=='__main__':
    a=argparse.ArgumentParser();a.add_argument('--verified-input-cache',type=pathlib.Path);a.add_argument('--out',type=pathlib.Path,default=HERE.parent/'assets');args=a.parse_args()
    for name,data in build(args.verified_input_cache).items():
        buf=json.dumps(data,ensure_ascii=False,separators=(',',':'),sort_keys=True).encode()
        (args.out/name).write_bytes(buf)
        print(name,hashlib.sha256(buf).hexdigest())
