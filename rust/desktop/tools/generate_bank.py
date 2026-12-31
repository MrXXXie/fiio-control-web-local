"""Run from rust/desktop with a local AutoEq Git checkout as argument. Requires numpy."""
from pathlib import Path
import json, numpy as np, subprocess, sys, struct, zlib
repo = Path(sys.argv[1])
revision = "7ae0f56d53074872b028649617a22bbb4232feb7"
chunks = {}
entries=json.loads(Path('assets/entries.json').read_text(encoding='utf8'))
keys=[(n,m['source'],m['rig'],m['form']) for n in sorted(entries) for m in entries[n]]
hz=np.geomspace(20,20000,256)
def save(i,f,y):
    f,y=np.asarray(f,float),np.asarray(y,float)
    assert len(f)==len(y) and len(f)>100 and np.all(np.diff(f)>0) and f[0]<=21 and f[-1]>=19500 and np.isfinite(y).all()
    x=np.interp(np.log(hz),np.log(f),y)-np.interp(np.log(1000),np.log(f),y)
    scaled=np.rint(x*20)
    assert np.max(np.abs(scaled))<=32767
    chunks[i] = zlib.compress(np.diff(scaled, prepend=0).astype('<i2').tobytes(),9)
def from_git():
    blobs={}
    for line in subprocess.check_output(['git','-c','core.quotepath=false','ls-tree','-r',revision,'results'],cwd=repo).decode().splitlines():
        if not line.endswith('.csv') or line.count('/') != 4: continue
        meta,path=line.split('\t')
        _,source,form,name,_=path.split('/')
        blobs[source,form,name]=meta.split()[-1]
    proc=subprocess.Popen(['git','cat-file','--batch'],cwd=repo,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
    for i,(n,s,r,f) in enumerate(keys):
        sha=blobs.get((s,r+' '+f,n)) or blobs.get((s,f,n))
        if not sha:continue
        proc.stdin.write((sha+'\n').encode());proc.stdin.flush()
        body=proc.stdout.read(int(proc.stdout.readline().split()[-1]))
        proc.stdout.read(1)
        xy=np.loadtxt(body.splitlines()[1:],delimiter=',',usecols=(0,1))
        save(i,*xy.T)
    proc.stdin.close();proc.wait()

from_git()
offsets = [4*(len(keys)+1)]
for i in range(len(keys)):
    offsets.append(offsets[-1]+len(chunks.get(i,b'')))
print(len(chunks),len(keys))
assert len(chunks)==6804
Path('assets/bank.bin').write_bytes(struct.pack(f'<{len(offsets)}I',*offsets)+b''.join(chunks.values()))
