'use strict';

const fs = require('node:fs');

async function main() {
  const list = await (await fetch('http://127.0.0.1:9222/json')).json();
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
    } else if (msg.method === 'Runtime.consoleAPICalled') {
      console.log('[console]', msg.params.args.map((a) => a.value ?? a.description).join(' '));
    }
  });
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const msgId = ++id;
    pending.set(msgId, { resolve, reject });
    ws.send(JSON.stringify({ id: msgId, method, params }));
  });

  await send('Runtime.enable');
  const expression = `(async () => {
    const results = [];
    const rates = [9600, 57600, 115200, 460800];
    for (const baud of rates) {
      let port;
      try {
        port = await navigator.serial.requestPort({});
        const info = port.getInfo();
        await port.open({ baudRate: baud });
        results.push({ baud, ok: true, info });
        await port.close().catch((error) => results.push({ baud, closeError: error.name + ': ' + error.message }));
      } catch (error) {
        results.push({ baud, ok: false, error: error.name + ': ' + error.message, info: port && port.getInfo ? port.getInfo() : null });
      }
    }
    try {
      const port = await navigator.serial.requestPort({});
      await port.open();
      results.push({ baud: 'default', ok: true });
      await port.close().catch(() => {});
    } catch (error) {
      results.push({ baud: 'default', ok: false, error: error.name + ': ' + error.message });
    }
    return results;
  })()`;
  const result = await send('Runtime.evaluate', {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
  });
  console.log(JSON.stringify(result.result && result.result.value, null, 2));
  if (result.exceptionDetails) console.log('EXCEPTION', JSON.stringify(result.exceptionDetails, null, 2));
  ws.close();
}

main().catch((error) => { console.error(error.stack || error.message); process.exitCode = 1; });
