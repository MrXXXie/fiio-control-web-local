'use strict';

const fs = require('node:fs');
const path = require('node:path');

(async () => {
  const cdpPort = Number(process.env.FIIO_CDP_PORT || 9222);
  const list = await (await fetch(`http://127.0.0.1:${cdpPort}/json`)).json();
  const page = list.find((t) => t.type === 'page');
  if (!page) throw new Error('no page');
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  let id = 0;
  const pending = new Map();
  ws.addEventListener('message', (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      const p = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) p.reject(new Error(msg.error.message));
      else p.resolve(msg.result);
    }
  });
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const msgId = ++id;
    pending.set(msgId, { resolve, reject });
    ws.send(JSON.stringify({ id: msgId, method, params }));
  });
  const shot = await send('Page.captureScreenshot', { format: 'png' });
  const out = path.resolve(__dirname, '..', '_check', 'cdp-current.png');
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, Buffer.from(shot.data, 'base64'));
  const text = await send('Runtime.evaluate', { expression: 'document.body.innerText.slice(0, 800)', returnByValue: true });
  console.log(out);
  console.log(text.result.value);
  ws.close();
})().catch((error) => { console.error(error.stack || error.message); process.exitCode = 1; });
