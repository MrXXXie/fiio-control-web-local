"""Collect license notices for Windows normal dependencies selected by Cargo.lock.
Requires Windows release metadata from cargo metadata --locked --format-version 1
--filter-platform x86_64-pc-windows-msvc. No private paths are emitted.
"""
from pathlib import Path
import collections, concurrent.futures, csv, hashlib, io, json, re, sys
import urllib.request, urllib.parse
META=Path(sys.argv[1]); OUT=Path(sys.argv[2]); cache=Path(sys.argv[3]); cache.mkdir(exist_ok=True,parents=True)
m=json.loads(META.read_bytes()); ps={p["id"]:p for p in m["packages"]}; ns={n["id"]:n for n in m["resolve"]["nodes"]}
pending=[m["resolve"]["root"]];seen=set()
while pending:
    k=pending.pop()
    if k in seen:continue
    seen.add(k);pending.extend(d["pkg"] for d in ns[k]["deps"] if any(t["kind"] is None for t in d["dep_kinds"]))
texts={}; entries=[]; unresolved=[]
def legal(s):
    return any(s.lower().startswith(x) for x in ("license","licence","copying","copyright","notice","unlicense","ofl.","ufl.")) and not s.lower().endswith((".rs",".html",".png",".license"))
def get(url):
    key=cache/hashlib.sha256(url.encode()).hexdigest()
    if not key.is_file():
        req=urllib.request.Request(url,headers={"User-Agent":"FIIO-release-notice-collector"})
        with urllib.request.urlopen(req,timeout=25) as res: data=res.read()
        key.write_bytes(data)
    return key.read_bytes()
def get_pkg(p):
    root=Path(p["manifest_path"]).parent
    docs=[]
    for f in sorted(root.rglob("*")):
        if f.is_symlink() or not f.is_file() or not legal(f.name) or f.stat().st_size>1024*1024:continue
        v=f.read_bytes()
        if b"\0" not in v:
            docs.append((f.relative_to(root).as_posix(),v))
    # Several workspaces omit shared license text from packaged crate roots.
    if not any("/" not in n for n,_ in docs):
        vcs=root/".cargo_vcs_info.json"
        match=re.search(r"https?://github.com/([^/]+/[^/]+)",p.get("repository") or "")
        if vcs.is_file() and match:
            sha=json.loads(vcs.read_bytes())["git"]["sha1"];repo=match[1].removesuffix(".git")
            ls=json.loads(get(f"https://api.github.com/repos/{repo}/contents?ref={sha}"))
            for f in ls:
                if f["type"]=="file" and legal(f["name"]):docs.append((f["name"],get(f["download_url"])))
    if not docs and p['name']=='hexf-parse' and p.get('license')=='CC0-1.0':
        docs.append(('CC0-1.0 (declared in Cargo.toml; SPDX text)',get('https://raw.githubusercontent.com/spdx/license-list-data/v3.26.0/text/CC0-1.0.txt')))
    return p,docs
with concurrent.futures.ThreadPoolExecutor(max_workers=3) as e:
    for p,files in e.map(get_pkg,[ps[k] for k in sorted(seen) if ps[k].get("source")]):
        refs=[]
        for fname,raw in files:
            st=raw.decode("utf-8-sig",errors="replace").replace("\r\n","\n").strip()
            st = '\n'.join(line.rstrip() for line in st.splitlines())
            if not st:continue
            h=hashlib.sha256(st.encode()).hexdigest()
            texts[h]=st;refs.append((fname,h))
        entries.append((p["name"],p["version"],p.get("license"),refs))
        if not refs:unresolved.append((p["name"],p.get("license"),p.get("repository")))
if unresolved:raise RuntimeError(f'Missing license texts: {unresolved}')
out=io.StringIO(); print("Windows x64 third-party license notices — FiiO Control Studio 2.5.0\n",file=out)
print("Phosphor Icons — https://github.com/phosphor-icons/web\n"+(Path(__file__).parent.parent/"licenses/Phosphor-MIT.txt").read_text(encoding="utf8"),file=out)
print("AutoEq data — https://github.com/jaakkopasanen/AutoEq, commit 7ae0f56d53074872b028649617a22bbb4232feb7.\n"+(Path(__file__).parent.parent/"licenses/AutoEq-MIT.txt").read_text(encoding='utf-8-sig')+"\n",file=out)
print("Component, version, declared license expression and included original notice texts; identical texts are deduplicated by SHA-256. License choices in metadata do not supersede their full original terms.\nContains unmodified original code from MPL-2.0 dependencies. Their matching sources are available at https://crates.io/crates/<crate>/<version> .\n",file=out)
for n,v,l,r in sorted(entries):
    print(f'{n} {v} — {l} — https://crates.io/crates/{n}/{v}',file=out)
    for f,h in r:print(f'  {f}: {h[:24]}',file=out)
for h,t in sorted(texts.items()):print(f"\n===== {h[:24]} =====\n{t}\n",file=out)
OUT.write_text(out.getvalue().rstrip()+'\n',encoding="utf8"); print(f"{len(entries)} third-party crates, {len(texts)} distinct texts")
