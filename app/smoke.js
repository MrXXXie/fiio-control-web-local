'use strict';

/**
 * 自动冒烟测试：electron . --smoke-test
 *
 * 验证目标：
 *  1. 本地服务器能返回 /welcome，并且 Vue 页面真的渲染出内容；
 *  2. preload 注入成功（window.fiioLocal）；
 *  3. 页面存在 WebHID / Web Serial API（设备功能的前提）；
 *  4. SPA 深链接 /other/compat 能正常打开；
 *  5. 没有静态资源 404、preload 错误或渲染进程崩溃。
 *
 * 结果写入 outDir，退出码 0 表示通过，1 表示失败。
 */

const fs = require('node:fs');
const path = require('node:path');

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitForPaint(win, ms = 1400) {
  if (win.webContents.isLoading()) {
    await Promise.race([
      new Promise((resolve) => win.webContents.once('did-finish-load', resolve)),
      delay(2500),
    ]);
  }
  await delay(ms);
}

async function collectPage(win) {
  return win.webContents.executeJavaScript(
    `(() => {
      const app = document.querySelector('#app');
      const body = document.body;
      const text = body ? (body.innerText || '').trim() : '';
      return {
        href: location.href,
        title: document.title,
        readyState: document.readyState,
        appChildren: app ? app.children.length : 0,
        appHtmlChars: app ? app.innerHTML.length : 0,
        bodyChars: text.length,
        bodyText: text.slice(0, 5000),
        hid: typeof navigator.hid,
        hidGetDevices: navigator.hid ? typeof navigator.hid.getDevices : 'undefined',
        hidRequestDevice: navigator.hid ? typeof navigator.hid.requestDevice : 'undefined',
        serial: typeof navigator.serial,
        serialGetPorts: navigator.serial ? typeof navigator.serial.getPorts : 'undefined',
        serialRequestPort: navigator.serial ? typeof navigator.serial.requestPort : 'undefined',
        localBuild: !!(window.fiioLocal && window.fiioLocal.isLocalBuild),
        language: navigator.language,
        userAgent: navigator.userAgent,
        slowResources: performance.getEntriesByType('resource')
          .map((e) => ({ name: e.name, type: e.initiatorType, ms: Math.round(e.duration), size: e.transferSize }))
          .filter((e) => e.ms > 800)
          .sort((a, b) => b.ms - a.ms)
          .slice(0, 20),
        resourceCount: performance.getEntriesByType('resource').length,
      };
    })()`,
    true
  );
}

async function probeDeviceApis(win) {
  return win.webContents.executeJavaScript(
    `(async () => {
      const withTimeout = (promise, ms) => Promise.race([
        promise,
        new Promise((resolve) => setTimeout(() => resolve('TIMEOUT'), ms)),
      ]);
      const result = { hid: null, serial: null, errors: [] };
      try {
        const devices = await withTimeout(navigator.hid.getDevices(), 8000);
        result.hid = devices === 'TIMEOUT' ? 'TIMEOUT' : devices.map((d) => ({
          name: d.productName,
          vendorId: d.vendorId,
          productId: d.productId,
          connected: d.connected,
        }));
      } catch (err) {
        result.errors.push('hid: ' + String(err));
      }
      try {
        const ports = await withTimeout(navigator.serial.getPorts(), 2500);
        result.serial = ports === 'TIMEOUT' ? 'TIMEOUT' : ports.map((p) => {
          try { return p.getInfo(); } catch { return {}; }
        });
      } catch (err) {
        result.errors.push('serial: ' + String(err));
      }
      return result;
    })()`,
    true
  );
}

async function screenshot(win, outDir, name) {
  try {
    win.showInactive();
    await delay(450);
    const image = await win.webContents.capturePage();
    const file = path.join(outDir, name);
    fs.writeFileSync(file, image.toPNG());
    return file;
  } catch (err) {
    return '截图失败: ' + err.message;
  }
}

async function runSmoke({ app, win, baseUrl, state, log, outDir }) {
  log(`冒烟: 开始 baseUrl=${baseUrl} outDir=${outDir}`);
  fs.mkdirSync(outDir, { recursive: true });

  const report = {
    startedAt: new Date().toISOString(),
    baseUrl,
    electron: process.versions.electron,
    chrome: process.versions.chrome,
    node: process.versions.node,
    checks: {},
    welcome: null,
    compat: null,
    deviceApis: null,
    diagnostics: {
      consoleErrors: state.consoleErrors,
      preloadErrors: state.preloadErrors,
      renderGone: state.renderGone,
      loadFailures: state.loadFailures,
      httpErrors: state.httpErrors,
    },
    screenshots: [],
    warnings: [],
  };

  let passed = false;
  try {
    if (!baseUrl) throw new Error('本地服务器没有启动，无法执行本地模式冒烟测试');
    if (!win || win.isDestroyed()) throw new Error('主窗口不存在');

    await waitForPaint(win);
    log('冒烟: 欢迎页等待结束');
    try {
      report.welcome = await collectPage(win);
      log(`冒烟: 欢迎页已采集 href=${report.welcome.href} body=${report.welcome.bodyChars} app=${report.welcome.appChildren}`);
    } catch (err) {
      report.warnings.push('欢迎页采集失败: ' + err.message);
      log('冒烟: 欢迎页采集失败 ' + err.message);
    }
    report.screenshots.push(await screenshot(win, outDir, 'welcome.png'));
    log('冒烟: 欢迎页截图完成');

    try {
      report.deviceApis = await probeDeviceApis(win);
      log('冒烟: 设备 API 探测完成');
    } catch (err) {
      report.deviceApis = { hid: null, serial: null, errors: ['probe: ' + err.message] };
      report.warnings.push('设备 API 探测失败: ' + err.message);
      log('冒烟: 设备 API 探测失败 ' + err.message);
    }

    try {
      const nav = win.loadURL(baseUrl + '/other/compat');
      nav.catch(() => {});
      await Promise.race([
        nav,
        delay(12000).then(() => {
          throw new Error('兼容页加载超时');
        }),
      ]);
      await waitForPaint(win);
      report.compat = await collectPage(win);
      log(`冒烟: 兼容页已采集 href=${report.compat.href} app=${report.compat.appChildren}`);
      report.screenshots.push(await screenshot(win, outDir, 'compat.png'));
    } catch (err) {
      report.warnings.push('兼容性页面加载失败: ' + err.message);
      log('冒烟: 兼容页失败 ' + err.message);
    }

    const welcome = report.welcome;
    const compat = report.compat;
    if (!welcome) throw new Error('欢迎页没有采集到任何数据');

    const text = (welcome.title + '\n' + welcome.bodyText).toLowerCase();
    report.checks = {
      serverReachable: welcome.href.startsWith(baseUrl + '/welcome'),
      vueRendered: welcome.appChildren > 0 && welcome.appHtmlChars > 500,
      hasBranding: /fiio|飞傲/.test(text),
      preloadInjected: welcome.localBuild === true,
      webhidAvailable: welcome.hid === 'object' && welcome.hidGetDevices === 'function',
      webhidRequestDevice: welcome.hidRequestDevice === 'function',
      webserialAvailable: welcome.serial === 'object' && welcome.serialRequestPort === 'function',
      spaDeepLink: !!compat && compat.href.includes('/other/compat') && compat.appChildren > 0,
      noStatic404: state.httpErrors.length === 0,
      noPreloadErrors: state.preloadErrors.length === 0,
      noRendererCrash: state.renderGone.length === 0,
      noLoadFailures: state.loadFailures.length === 0,
    };
    passed = Object.values(report.checks).every(Boolean);
  } catch (err) {
    report.error = err.stack || err.message;
    log(`冒烟测试异常: ${report.error}`);
  }

  report.passed = passed;
  report.finishedAt = new Date().toISOString();

  const reportFile = path.join(outDir, 'smoke-report.json');
  fs.writeFileSync(reportFile, JSON.stringify(report, null, 2), 'utf8');
  log(`冒烟测试${passed ? '通过' : '失败'}，报告: ${reportFile}`);
  console.log('SMOKE_RESULT ' + JSON.stringify({
    passed,
    checks: report.checks,
    warnings: report.warnings,
    welcome: report.welcome && {
      href: report.welcome.href,
      title: report.welcome.title,
      bodyChars: report.welcome.bodyChars,
      appChildren: report.welcome.appChildren,
      hid: report.welcome.hid,
      serial: report.welcome.serial,
      slowResources: report.welcome.slowResources,
    },
    compat: report.compat && {
      href: report.compat.href,
      title: report.compat.title,
      appChildren: report.compat.appChildren,
    },
    deviceApis: report.deviceApis,
    diagnostics: report.diagnostics,
    error: report.error || null,
    reportFile,
    screenshots: report.screenshots,
  }));

  return passed ? 0 : 1;
}

module.exports = { runSmoke };
