'use strict';

/**
 * 本地静态服务器 + 飞傲官方接口反向代理。
 *
 * - 127.0.0.1 随机/固定端口提供镜像下来的 FIIO Control Web 静态资源；
 * - /ucenter-api、/usersystem-api、/fasthub、/api、/oauth 等接口转发到
 *   https://fiiocontrol.fiio.com，保证登录、云 PEQ、固件信息等在线功能可用；
 * - 其余未知路径回落到 index.html，支持 Vue history 路由。
 */

const http = require('node:http');
const fs = require('node:fs');
const fsp = fs.promises;
const path = require('node:path');

const OFFICIAL_ORIGIN = 'https://fiiocontrol.fiio.com';

const PROXY_PREFIXES = [
  '/ucenter-api',
  '/usersystem-api',
  '/fasthub',
  '/api/',
  '/oauth/',
  '/get-peq',
  '/update-peq',
  '/get-share-peq',
  '/delete-peq',
  '/set-peq-isshare',
  '/add-peq',
  '/search-peq',
  '/get-peq-official-list',
  '/search-peq-official',
];

const SECURITY_HEADERS = {
  'X-Content-Type-Options': 'nosniff',
  'Referrer-Policy': 'no-referrer',
  'X-Frame-Options': 'DENY',
  'Permissions-Policy': 'camera=(), microphone=(), geolocation=()',
  'Content-Security-Policy': [
    "default-src 'self'",
    "script-src 'self' 'unsafe-inline'",
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob: https:",
    "media-src 'self' blob:",
    "font-src 'self' data:",
    "connect-src 'self' https://fiiocontrol.fiio.com",
    "worker-src 'self' blob:",
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
  ].join('; '),
};

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.webmanifest': 'application/manifest+json; charset=utf-8',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
  '.wav': 'audio/wav',
  '.mp3': 'audio/mpeg',
  '.ogg': 'audio/ogg',
  '.wasm': 'application/wasm',
  '.txt': 'text/plain; charset=utf-8',
  '.map': 'application/json; charset=utf-8',
};

const HOP_BY_HOP = new Set([
  'connection',
  'keep-alive',
  'proxy-authenticate',
  'proxy-authorization',
  'te',
  'trailer',
  'transfer-encoding',
  'upgrade',
]);

function isProxyPath(pathname) {
  return PROXY_PREFIXES.some((prefix) => {
    if (prefix.endsWith('/')) return pathname.startsWith(prefix);
    return pathname === prefix || pathname.startsWith(prefix + '/');
  });
}

function contentTypeFor(filePath) {
  return MIME[path.extname(filePath).toLowerCase()] || 'application/octet-stream';
}

function rewriteLocation(value, port) {
  if (!value) return value;
  if (value.startsWith(OFFICIAL_ORIGIN)) {
    return value.replace(OFFICIAL_ORIGIN, `http://127.0.0.1:${port}`);
  }
  return value;
}

/**
 * 官方接口会设置 Domain=.fiio.com、Secure 等属性；这些属性在 127.0.0.1 的
 * http 源上会被浏览器拒绝，因此转成本机 host-only cookie。
 */
function sanitizeCookie(cookie) {
  return cookie
    .replace(/;\s*Domain=[^;]*/gi, '')
    .replace(/;\s*Secure/gi, '')
    .replace(/;\s*SameSite=None/gi, '; SameSite=Lax')
    .replace(/;\s*Partitioned/gi, '');
}

function securityHeaders(extra = {}) {
  return { ...SECURITY_HEADERS, ...extra };
}

function sendJson(res, status, payload) {
  const body = Buffer.from(JSON.stringify(payload), 'utf8');
  res.writeHead(status, securityHeaders({
    'Content-Type': 'application/json; charset=utf-8',
    'Content-Length': body.length,
    'Cache-Control': 'no-store',
  }));
  res.end(body);
}

async function readBody(req, limit = 2 * 1024 * 1024) {
  const chunks = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    if (size > limit) {
      const err = new Error('请求体过大');
      err.code = 'E_BODY_TOO_LARGE';
      throw err;
    }
    chunks.push(chunk);
  }
  return chunks.length ? Buffer.concat(chunks) : undefined;
}

async function proxyRequest(req, res, ctx) {
  const started = Date.now();
  let body;
  try {
    body = await readBody(req);
  } catch (err) {
    if (err.code === 'E_BODY_TOO_LARGE') return sendJson(res, 413, { message: '请求体过大' });
    throw err;
  }

  const headers = {};
  for (const [key, value] of Object.entries(req.headers)) {
    const lower = key.toLowerCase();
    if (lower === 'host' || lower === 'content-length' || lower === 'accept-encoding') continue;
    if (lower === 'connection' || HOP_BY_HOP.has(lower)) continue;
    if (lower === 'origin') {
      headers.origin = OFFICIAL_ORIGIN;
      continue;
    }
    if (lower === 'referer') {
      headers.referer = OFFICIAL_ORIGIN + '/welcome';
      continue;
    }
    headers[lower] = value;
  }

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 30000);
  try {
    const upstream = await fetch(OFFICIAL_ORIGIN + req.url, {
      method: req.method,
      headers,
      body,
      redirect: 'manual',
      signal: controller.signal,
    });

    const responseHeaders = {};
    for (const [key, value] of upstream.headers) {
      const lower = key.toLowerCase();
      if (HOP_BY_HOP.has(lower)) continue;
      if (lower === 'content-encoding' || lower === 'content-length') continue;
      if (lower === 'set-cookie') continue;
      if (lower === 'location') {
        responseHeaders.location = rewriteLocation(value, ctx.state.port);
        continue;
      }
      responseHeaders[lower] = value;
    }

    const cookies = typeof upstream.headers.getSetCookie === 'function'
      ? upstream.headers.getSetCookie()
      : [];
    if (cookies.length) responseHeaders['set-cookie'] = cookies.map(sanitizeCookie);

    const buf = Buffer.from(await upstream.arrayBuffer());
    responseHeaders['content-length'] = String(buf.length);
    responseHeaders['cache-control'] = responseHeaders['cache-control'] || 'no-store';
    responseHeaders['x-content-type-options'] = 'nosniff';
    res.writeHead(upstream.status, responseHeaders);
    res.end(req.method === 'HEAD' ? undefined : buf);
    ctx.log(`${req.method} ${req.url} -> ${upstream.status} (${Date.now() - started}ms, proxy)`);
  } catch (err) {
    const aborted = err && (err.name === 'AbortError' || err.code === 'ABORT_ERR');
    ctx.log(`代理失败 ${req.method} ${req.url}: ${aborted ? '超时' : err.message}`);
    if (!res.headersSent) {
      sendJson(res, aborted ? 504 : 502, {
        message: aborted
          ? '连接飞傲服务器超时，请检查网络后重试。'
          : '本地代理无法连接飞傲服务器，请检查网络后重试。',
      });
    } else {
      res.end();
    }
  } finally {
    clearTimeout(timer);
  }
}

function safeJoin(root, requestPath) {
  // decodeURIComponent 已在上层完成；这里再防御一次空字节和绝对路径
  const clean = requestPath.replace(/\0/g, '').replace(/^[/\\]+/, '');
  const joined = path.resolve(root, clean);
  const rootWithSep = path.resolve(root) + path.sep;
  if (joined !== path.resolve(root) && !joined.startsWith(rootWithSep)) return null;
  return joined;
}

async function serveIndex(res, ctx, req, cacheable = false) {
  const file = path.join(ctx.siteRoot, 'index.html');
  let stat;
  try {
    stat = await fsp.stat(file);
  } catch {
    return sendJson(res, 500, { message: '本地站点文件缺失，请重新安装应用。' });
  }
  const headers = securityHeaders({
    'Content-Type': 'text/html; charset=utf-8',
    'Content-Length': stat.size,
    'Cache-Control': cacheable ? 'no-cache' : 'no-store',
  });
  res.writeHead(200, headers);
  if (req.method === 'HEAD') return res.end();
  fs.createReadStream(file).on('error', () => res.end()).pipe(res);
}

async function handleRequest(req, res, ctx) {
  const host = (req.headers.host || '').toLowerCase();
  const expected = [`127.0.0.1:${ctx.state.port}`, `localhost:${ctx.state.port}`];
  if (!expected.includes(host)) {
    return sendJson(res, 403, { message: 'Forbidden' });
  }

  // 浏览器跨站请求可能借本机代理带上 127.0.0.1 的 Cookie；只接受本地页面自身。
  const requestOrigin = req.headers.origin;
  if (requestOrigin) {
    const allowedOrigins = [
      `http://127.0.0.1:${ctx.state.port}`,
      `http://localhost:${ctx.state.port}`,
    ];
    if (!allowedOrigins.includes(requestOrigin)) {
      return sendJson(res, 403, { message: 'Forbidden origin' });
    }
  }
  if (req.headers['sec-fetch-site'] === 'cross-site') {
    return sendJson(res, 403, { message: 'Forbidden cross-site request' });
  }

  if (req.method === 'OPTIONS') {
    res.writeHead(204);
    return res.end();
  }
  if (req.method !== 'GET' && req.method !== 'HEAD' && req.method !== 'POST' && req.method !== 'PUT' && req.method !== 'DELETE' && req.method !== 'PATCH') {
    return sendJson(res, 405, { message: 'Method Not Allowed' });
  }

  let url;
  try {
    url = new URL(req.url, `http://127.0.0.1:${ctx.state.port}`);
  } catch {
    return sendJson(res, 400, { message: 'Bad Request' });
  }

  let pathname;
  try {
    pathname = decodeURIComponent(url.pathname);
  } catch {
    return sendJson(res, 400, { message: 'Bad Request' });
  }

  if (isProxyPath(pathname)) {
    return proxyRequest(req, res, ctx);
  }

  if (req.method !== 'GET' && req.method !== 'HEAD') {
    return sendJson(res, 405, { message: 'Method Not Allowed' });
  }

  let filePath = safeJoin(ctx.siteRoot, pathname === '/' ? 'index.html' : pathname);
  if (!filePath) return sendJson(res, 403, { message: 'Forbidden' });

  let stat = null;
  try {
    stat = await fsp.stat(filePath);
  } catch {
    stat = null;
  }

  if (stat && stat.isDirectory()) {
    filePath = path.join(filePath, 'index.html');
    try {
      stat = await fsp.stat(filePath);
    } catch {
      stat = null;
    }
  }

  // 已存在的静态资源
  if (stat && stat.isFile()) {
    const ext = path.extname(filePath).toLowerCase();
    const headers = securityHeaders({
      'Content-Type': contentTypeFor(filePath),
      'Content-Length': stat.size,
      'Cache-Control': pathname.startsWith('/static/')
        ? 'public, max-age=31536000, immutable'
        : 'no-cache',
    });
    res.writeHead(200, headers);
    if (req.method === 'HEAD') return res.end();
    const stream = fs.createReadStream(filePath);
    stream.on('error', (err) => {
      ctx.log(`读取静态文件失败 ${filePath}: ${err.message}`);
      res.destroy();
    });
    return stream.pipe(res);
  }

  // 带扩展名却不存在：说明是缺失的 chunk/图片，明确 404，避免把 HTML 当 JS 返回
  if (path.extname(pathname) !== '') {
    ctx.onHttpError?.(pathname, 404);
    res.writeHead(404, securityHeaders({ 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store' }));
    return res.end('Not Found');
  }

  // SPA 路由回落到 index.html
  return serveIndex(res, ctx, req);
}

function tryListen(port, siteRoot, log, onHttpError) {
  return new Promise((resolve) => {
    const state = { port };
    const ctx = { siteRoot, state, log, onHttpError };
    const server = http.createServer((req, res) => {
      Promise.resolve(handleRequest(req, res, ctx)).catch((err) => {
        log(`处理请求失败 ${req.method} ${req.url}: ${err.stack || err.message}`);
        if (!res.headersSent) {
          res.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' });
          res.end('Internal Server Error');
        } else {
          res.end();
        }
      });
    });
    server.keepAliveTimeout = 5000;
    const onError = (err) => {
      server.removeListener('listening', onListening);
      if (err.code === 'EADDRINUSE' || err.code === 'EACCES') resolve(null);
      else resolve({ error: err });
    };
    const onListening = () => {
      server.removeListener('error', onError);
      state.port = server.address().port;
      server.on('error', (err) => log(`本地服务器错误: ${err.message}`));
      resolve({
        server,
        port: state.port,
        url: `http://127.0.0.1:${state.port}`,
        close: () => new Promise((done) => server.close(() => done())),
      });
    };
    server.once('error', onError);
    server.once('listening', onListening);
    server.listen(port, '127.0.0.1');
  });
}

async function startServer({ siteRoot, log, preferredPorts = [35721, 35722, 35723, 35724, 35725, 35726, 35727, 35728, 35729, 35730], onHttpError }) {
  if (!fs.existsSync(path.join(siteRoot, 'index.html'))) {
    throw new Error(`本地站点不完整：${siteRoot}\\index.html 不存在`);
  }
  for (const port of preferredPorts) {
    const result = await tryListen(port, siteRoot, log, onHttpError);
    if (result && !result.error) return result;
    if (result && result.error) log(`端口 ${port} 启动失败: ${result.error.message}`);
  }
  log('固定端口均被占用，改用系统随机端口（本次运行设置不会与上次共享）');
  const result = await tryListen(0, siteRoot, log, onHttpError);
  if (!result || result.error) throw result?.error || new Error('无法启动本地服务器');
  return result;
}

module.exports = {
  startServer,
  OFFICIAL_ORIGIN,
  PROXY_PREFIXES,
};
