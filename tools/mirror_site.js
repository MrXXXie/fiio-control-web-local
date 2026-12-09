/**
 * 把 fiiocontrol.fiio.com 的静态资源镜像到本地 site/ 目录。
 * - 从 index.html 与已下载的 JS/CSS 中递归发现 /static/... 引用
 * - 只下载同源静态文件，不抓取接口
 * 用法: node tools/mirror_site.js
 */
const fs = require('fs');
const path = require('path');

const ORIGIN = 'https://fiiocontrol.fiio.com';
const ROOT = path.resolve(__dirname, '..');
const SITE = path.join(ROOT, 'site');

const seed = ['/', '/welcome'];
const seen = new Set();
const queue = [];
const failed = [];

function enqueue(p) {
  if (!p || seen.has(p)) return;
  seen.add(p);
  queue.push(p);
}

function extractRefs(text) {
  const refs = new Set();
  // JS/CSS/HTML 中出现的站内绝对静态资源
  const re = /(?:["'`(])((?:\/)?static\/[A-Za-z0-9_@./%+\- ]+\.(?:js|css|png|jpe?g|webp|gif|svg|woff2?|ttf|otf|json|wasm|mp3|ogg|wav))/g;
  let m;
  while ((m = re.exec(text))) refs.add(m[1]);
  // import() 里可能带 "static/js/xxx.js"（无前导斜杠）
  const re2 = /["'`](static\/[A-Za-z0-9_@./%+\-]+\.(?:js|css|png|jpe?g|webp|gif|svg|woff2?|ttf|otf))["'`]/g;
  while ((m = re2.exec(text))) refs.add(m[1]);
  return [...refs];
}

function localPathFor(urlPath) {
  const clean = decodeURIComponent(urlPath.split('?')[0]);
  let rel = clean.replace(/^\/+/, '');
  if (rel === '' || refIsRouteOnly(clean)) rel = 'index.html';
  return path.join(SITE, rel);
}

function refIsRouteOnly(p) {
  return p === '/' || p === '/welcome';
}

async function download(urlPath, isDocument) {
  const url = ORIGIN + urlPath;
  const res = await fetch(url, {
    redirect: 'follow',
    headers: { 'User-Agent': 'Mozilla/5.0 FiiO-Control-Local-Mirror' },
  });
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}`);
  const buf = Buffer.from(await res.arrayBuffer());
  const dest = localPathFor(urlPath);
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.writeFileSync(dest, buf);
  return { buf, dest, contentType: res.headers.get('content-type') || '' };
}

(async () => {
  fs.mkdirSync(SITE, { recursive: true });
  // 先把首页 HTML 保存为 index.html；/welcome 也存一份，交由本地服务器回退到 index.html
  const indexRes = await download('/welcome');
  fs.writeFileSync(path.join(SITE, 'index.html'), indexRes.buf);
  for (const r of extractRefs(indexRes.buf.toString('utf8'))) enqueue(r.replace(/^static\//, '/static/'));

  let ok = 0;
  while (queue.length) {
    const p = queue.shift();
    const normalized = p.startsWith('/') ? p : '/' + p;
    let out;
    try {
      out = await download(normalized);
      ok++;
    } catch (e) {
      failed.push(`${normalized} -> ${e.message}`);
      console.error('[FAIL]', normalized, e.message);
      continue;
    }
    const ext = path.extname(normalized).toLowerCase();
    if (['.js', '.css', '.svg', '.json', '.html'].includes(ext) || out.contentType.includes('text')) {
      const text = out.buf.toString('utf8');
      for (const r of extractRefs(text)) enqueue(r.startsWith('/') ? r : '/' + r);
    }
    if (ok % 20 === 0) console.log(`[${ok}] ${normalized}`);
  }

  // 额外常见入口
  for (const extra of ['/manifest.webmanifest', '/sw.js', '/FiiO.ico', '/favicon.ico']) {
    try {
      await download(extra);
      ok++;
    } catch {
      /* 不存在则忽略 */
    }
  }

  const manifest = {
    origin: ORIGIN,
    mirroredAt: new Date().toISOString(),
    files: [...seen],
    failed,
  };
  fs.writeFileSync(path.join(ROOT, 'mirror-manifest.json'), JSON.stringify(manifest, null, 2));
  console.log(`\n完成: ${ok} 个文件, 失败 ${failed.length}`);
  if (failed.length) console.log(failed.join('\n'));
})();
