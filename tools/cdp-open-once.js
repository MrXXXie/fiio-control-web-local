'use strict';

async function main() {
  const baud = Number(process.env.FIIO_BAUD || 9600);
  const cdpPort = Number(process.env.FIIO_CDP_PORT || 9222);
  const list = await (await fetch(`http://127.0.0.1:${cdpPort}/json`)).json();
  const page = list.find((t) => t.type === 'page' && t.url.includes('35721'));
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
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message));
      else resolve(msg.result);
    }
  });
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const msgId = ++id;
    pending.set(msgId, { resolve, reject });
    ws.send(JSON.stringify({ id: msgId, method, params }));
  });
  await send('Runtime.enable');
  const expression = `(async () => {
    try {
      const port = await navigator.serial.requestPort({});
      const info = port.getInfo();
      await port.open({ baudRate: ${baud} });
      const result = { ok: true, baud: ${baud}, info };
      await port.close().catch((error) => { result.closeError = error.name + ': ' + error.message; });
      return result;
    } catch (error) {
      return { ok: false, baud: ${baud}, error: error.name + ': ' + error.message };
    }
  })()`;
  const result = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
  console.log(JSON.stringify(result.result && result.result.value, null, 2));
  if (result.exceptionDetails) console.log(JSON.stringify(result.exceptionDetails, null, 2));
  ws.close();
}

main().catch((error) => { console.error(error.stack || error.message); process.exitCode = 1; });
