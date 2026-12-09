'use strict';

/**
 * 通过 Chrome DevTools Protocol 自动操作开发版窗口：
 *  连接设备 → 串行端口 → 连接
 * 全程收集页面 console，定位 Web Serial 打开失败的真实原因。
 *
 * 仅用于开发调试，不随安装包分发。
 */

const fs = require('node:fs');
const path = require('node:path');

const DEBUG_PORT = Number(process.env.FIIO_CDP_PORT || 9222);
const OUT = path.resolve(__dirname, '..', '_check', 'cdp-after-connect.png');

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function getTarget() {
  const res = await fetch(`http://127.0.0.1:${DEBUG_PORT}/json`);
  if (!res.ok) throw new Error(`CDP /json HTTP ${res.status}`);
  const targets = await res.json();
  const page = targets.find((t) => t.type === 'page' && t.url.includes('127.0.0.1:35721'));
  if (!page) throw new Error('没有找到本地页面 target');
  return page;
}

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 1;
    this.pending = new Map();
    this.consoleLines = [];
    this.errors = [];
  }

  async open() {
    await new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve, { once: true });
      this.ws.addEventListener('error', reject, { once: true });
    });
    this.ws.addEventListener('message', (event) => this.onMessage(event));
  }

  onMessage(event) {
    const msg = JSON.parse(event.data);
    if (msg.id) {
      const pending = this.pending.get(msg.id);
      if (!pending) return;
      this.pending.delete(msg.id);
      if (msg.error) pending.reject(new Error(`${msg.error.message} (${msg.error.code})`));
      else pending.resolve(msg.result);
      return;
    }
    if (msg.method === 'Runtime.consoleAPICalled') {
      const values = (msg.params.args || []).map((arg) => {
        if ('value' in arg) return String(arg.value);
        if (arg.description) return arg.description;
        return arg.type;
      });
      const line = `[console:${msg.params.type}] ${values.join(' ')}`;
      this.consoleLines.push(line);
      console.log(line);
    } else if (msg.method === 'Runtime.exceptionThrown') {
      const detail = msg.params.exceptionDetails;
      const text = `[exception] ${detail.text} ${detail.exception && (detail.exception.description || detail.exception.value) || ''}`;
      this.errors.push(text);
      console.log(text);
    } else if (msg.method === 'Log.entryAdded') {
      const entry = msg.params.entry;
      if (entry.level === 'error' || entry.level === 'warning') {
        const line = `[log:${entry.level}] ${entry.text}`;
        this.errors.push(line);
        console.log(line);
      }
    }
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async evaluate(expression) {
    const result = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
      userGesture: true,
    });
    if (result.exceptionDetails) {
      throw new Error(result.exceptionDetails.text || 'evaluate failed');
    }
    return result.result.value;
  }

  async click(point) {
    const common = { x: point.x, y: point.y, button: 'left', clickCount: 1 };
    await this.send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...common, buttons: 0 });
    await this.send('Input.dispatchMouseEvent', { type: 'mousePressed', ...common, buttons: 1 });
    await this.send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...common, buttons: 0 });
  }

  close() {
    this.ws.close();
  }
}

function findClickableExpression(text) {
  return `(() => {
    const nodes = Array.from(document.querySelectorAll('button, a, div, span, label'));
    const target = nodes.find((el) => {
      if (!el.offsetParent) return false;
      const own = Array.from(el.childNodes).filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent.trim()).join('');
      return own === ${JSON.stringify(text)};
    }) || nodes.find((el) => el.offsetParent && el.textContent.trim() === ${JSON.stringify(text)});
    if (!target) return null;
    const r = target.getBoundingClientRect();
    return {
      x: Math.round(r.x + r.width / 2),
      y: Math.round(r.y + r.height / 2),
      tag: target.tagName,
      cls: String(target.className || '').slice(0, 120),
      text: target.textContent.trim().slice(0, 80),
    };
  })()`;
}

async function main() {
  const target = await getTarget();
  console.log('target:', target.url);
  const cdp = new Cdp(target.webSocketDebuggerUrl);
  await cdp.open();
  await cdp.send('Runtime.enable');
  await cdp.send('Log.enable');
  await cdp.send('Page.enable');
  await sleep(1000);

  const buttons = await cdp.evaluate(`(() => Array.from(document.querySelectorAll('button')).filter((b) => b.offsetParent).map((b) => b.textContent.trim()).filter(Boolean))()`);
  console.log('buttons:', JSON.stringify(buttons));

  let point = await cdp.evaluate(findClickableExpression('连接设备'));
  if (!point) throw new Error('找不到“连接设备”按钮');
  console.log('click 连接设备:', JSON.stringify(point));
  await cdp.click(point);
  await sleep(1500);

  const modalText = await cdp.evaluate(`(() => { const el = Array.from(document.querySelectorAll('.el-dialog, .el-message-box, [role="dialog"]')).find((e) => e.offsetParent); return el ? el.innerText.slice(0, 1200) : document.body.innerText.slice(0, 1200); })()`);
  console.log('--- modal/body text ---\n' + modalText);

  point = await cdp.evaluate(findClickableExpression('串行端口'));
  if (point) {
    console.log('click 串行端口:', JSON.stringify(point));
    await cdp.click(point);
    await sleep(500);
  } else {
    console.log('没有找到“串行端口”文字，尝试点 radio');
  }

  point = await cdp.evaluate(findClickableExpression('连接'));
  if (!point) throw new Error('找不到“连接”按钮');
  console.log('click 连接:', JSON.stringify(point));
  await cdp.click(point);
  await sleep(5000);

  const after = await cdp.evaluate(`(() => ({ body: document.body.innerText.slice(-1500), dialogs: Array.from(document.querySelectorAll('.el-dialog, .el-message-box, [role="dialog"]')).filter((e) => e.offsetParent).map((e) => e.innerText.slice(0, 800)) }))()`);
  console.log('--- after ---\n' + JSON.stringify(after, null, 2));

  try {
    const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
    fs.mkdirSync(path.dirname(OUT), { recursive: true });
    fs.writeFileSync(OUT, Buffer.from(shot.data, 'base64'));
    console.log('screenshot:', OUT);
  } catch (error) {
    console.log('screenshot failed:', error.message);
  }

  console.log('--- console lines ---');
  console.log(cdp.consoleLines.join('\n') || '(none)');
  console.log('--- errors ---');
  console.log(cdp.errors.join('\n') || '(none)');
  cdp.close();
}

main().catch((error) => {
  console.error('FAILED:', error.stack || error.message);
  process.exitCode = 1;
});
