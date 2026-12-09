'use strict';

/**
 * FIIO Control Web 本地桌面版主进程。
 *
 * 设计目标：
 *  - 双击 exe 即可在本地启动飞傲官方 Web 控制台（静态资源随包分发）；
 *  - 自动处理 WebHID / Web Serial 的权限与设备选择；
 *  - 登录、云 PEQ、固件信息等接口通过本地反向代理访问官方服务器；
 *  - 保留“在线模式”，直接加载 https://fiiocontrol.fiio.com/welcome。
 */

const fs = require('node:fs');
const path = require('node:path');
const {
  app,
  BrowserWindow,
  dialog,
  shell,
  session,
  Menu,
  screen,
} = require('electron');

const { Config } = require('./config');
const logger = require('./logger');
const { startServer, OFFICIAL_ORIGIN } = require('./server');
const { setupDeviceAccess } = require('./device-access');
const { LinkClient } = require('./link-client');
const { buildMenu } = require('./menu');
const { runSmoke } = require('./smoke');

const ENHANCE_SCRIPT = path.join(__dirname, 'enhance.js');
const SMOKE = process.argv.includes('--smoke-test');
const SERIAL_DEBUG = process.env.FIIO_SERIAL_DEBUG === '1';
const APP_TITLE = 'FIIO Control Web';
const OFFICIAL_WELCOME = OFFICIAL_ORIGIN + '/welcome';
const SITE_ROOT = path.join(__dirname, '..', 'site');
const PRELOAD = path.join(__dirname, 'preload.js');
const ICON = path.join(__dirname, '..', 'build', 'icon.ico');

if (SMOKE) {
  // 某些 Windows 沙箱/受控环境禁止在系统 Temp 下 mkdtemp，这里放到项目 _check 目录。
  const smokeData = path.join(process.cwd(), '_check', 'smoke-userdata');
  fs.rmSync(smokeData, { recursive: true, force: true });
  fs.mkdirSync(smokeData, { recursive: true });
  app.setPath('userData', smokeData);
  app.setPath('sessionData', smokeData);
} else if (process.env.FIIO_USER_DATA) {
  // 调试/便携场景可指定可写的数据目录，避免系统 AppData 被 ACL 锁定时缓存初始化失败。
  const customData = path.resolve(process.env.FIIO_USER_DATA);
  fs.mkdirSync(customData, { recursive: true });
  app.setPath('userData', customData);
  app.setPath('sessionData', customData);
}

// 部分设备的 HID 接口可能被 Chromium 的 blocklist 拦截，本地版明确放开。
app.commandLine.appendSwitch('disable-hid-blocklist');
app.commandLine.appendSwitch('disable-serial-blocklist');

let mainWindow = null;
let helpWindow = null;
let localServer = null;
let config = null;
let log = logger.log;
const linkClient = new LinkClient({ log });
let appInfo = {};
let boundsTimer = null;
let switching = false;
let lastLoadErrorAt = 0;
let localAssetWarningShown = false;
let smokeState = null;

// 本地服务器在返回 404（带扩展名的静态资源）时收集，用于启动后提示安装不完整。
const httpErrors = [];

function getLogDir() {
  return path.join(app.getPath('userData'), 'logs');
}

function readBuildInfo() {
  try {
    return JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'build-info.json'), 'utf8'));
  } catch {
    return null;
  }
}

function iconOption() {
  return fs.existsSync(ICON) ? ICON : undefined;
}

function openExternal(url) {
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return Promise.resolve();
    return shell.openExternal(parsed.href);
  } catch {
    return Promise.resolve();
  }
}

function isAllowedPage(url) {
  if (!url) return false;
  if (localServer && (url === localServer.url || url.startsWith(localServer.url + '/'))) return true;
  return url === OFFICIAL_ORIGIN || url.startsWith(OFFICIAL_ORIGIN + '/');
}

function installNavigationGuards(contents) {
  contents.setWindowOpenHandler(({ url }) => {
    openExternal(url);
    return { action: 'deny' };
  });

  const guard = (event, url) => {
    if (isAllowedPage(url)) return;
    event.preventDefault();
    log(`拦截页面内跳转: ${url}`);
    openExternal(url);
  };
  contents.on('will-navigate', guard);
  contents.on('will-redirect', guard);

  contents.on('will-attach-webview', (event) => {
    event.preventDefault();
  });
}

function attachDiagnostics(contents, state) {
  if (!state) {
    state = { consoleErrors: [], preloadErrors: [], renderGone: [], loadFailures: [] };
  }
  contents.on('console-message', (...args) => {
    let level;
    let message;
    let line;
    let sourceId;
    if (args[0] && typeof args[0] === 'object' && 'message' in args[0]) {
      const event = args[0];
      level = event.level;
      message = event.message;
      line = event.lineNumber;
      sourceId = event.sourceId;
    } else {
      [, level, message, line, sourceId] = args;
    }
    if (level === 'error' || level === 3) {
      const text = String(message || '');
      log(`渲染器 console 错误: ${text} (${sourceId || ''}:${line || 0})`);
      state.consoleErrors.push({
        message: text,
        line: Number(line) || 0,
        sourceId: String(sourceId || ''),
      });
    } else if (SERIAL_DEBUG) {
      log(`渲染器 console: ${String(message || '')}`);
    }
  });

  contents.on('preload-error', (_event, preloadPath, error) => {
    state.preloadErrors.push({
      preloadPath,
      message: error && (error.stack || error.message || String(error)),
    });
    log(`preload 加载失败: ${preloadPath} ${error && error.message}`);
  });

  contents.on('render-process-gone', (_event, details) => {
    state.renderGone.push(details);
    log(`渲染进程退出: reason=${details.reason} exitCode=${details.exitCode}`);
  });

  contents.on('did-fail-load', (_event, code, desc, url, isMainFrame) => {
    if (!isMainFrame) return;
    state.loadFailures.push({ code, desc, url });
  });
}

function applyZoom(factor) {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  const clamped = Math.min(1.8, Math.max(0.6, Number(factor) || 1));
  config.set('zoomFactor', clamped);
  mainWindow.webContents.setZoomFactor(clamped);
}

function changeZoom(direction) {
  const current = Number(config.get('zoomFactor')) || 1;
  applyZoom(direction > 0 ? current * 1.1 : current / 1.1);
}

function scheduleBoundsSave() {
  clearTimeout(boundsTimer);
  boundsTimer = setTimeout(saveBounds, 600);
}

function saveBounds() {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  if (mainWindow.isMinimized()) return;
  if (mainWindow.isFullScreen()) return;
  const normal = mainWindow.getNormalBounds();
  config.set('windowBounds', {
    x: normal.x,
    y: normal.y,
    width: normal.width,
    height: normal.height,
    maximized: mainWindow.isMaximized(),
  });
}

function resolveBounds() {
  const saved = config.get('windowBounds') || {};
  const width = Math.max(1000, Math.round(Number(saved.width) || 1360));
  const height = Math.max(680, Math.round(Number(saved.height) || 900));
  const x = Number(saved.x);
  const y = Number(saved.y);
  if (Number.isFinite(x) && Number.isFinite(y)) {
    try {
      const display = screen.getDisplayMatching({ x, y, width, height });
      const area = display.workArea;
      const intersects =
        x < area.x + area.width - 80 &&
        x + width > area.x + 80 &&
        y < area.y + area.height - 60 &&
        y + height > area.y + 60;
      if (intersects) return { x: Math.round(x), y: Math.round(y), width, height };
    } catch {
      /* 交给默认居中 */
    }
  }
  return { width, height };
}

function currentTargetUrl() {
  const mode = config && config.get('mode');
  if (mode === 'online' || !localServer) return OFFICIAL_WELCOME;
  return localServer.url + '/welcome';
}

async function switchMode(mode, { quiet = false } = {}) {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  if (mode !== 'local' && mode !== 'online') return;
  if (mode === 'local' && !localServer) {
    if (!quiet) {
      dialog.showMessageBox(mainWindow, {
        type: 'error',
        title: '本地模式不可用',
        message: '本地站点服务器没有启动成功',
        detail: '请查看日志或重新安装应用。现在仍可切换到在线模式使用官方页面。',
        buttons: ['确定'],
        noLink: true,
      });
    }
    return;
  }
  if (switching) return;
  switching = true;
  try {
    config.set('mode', mode);
    refreshMenu();
    const url = mode === 'local' ? localServer.url + '/welcome' : OFFICIAL_WELCOME;
    log(`切换模式: ${mode} -> ${url}`);
    await mainWindow.loadURL(url);
  } catch (err) {
    log(`切换模式失败: ${err.message}`);
  } finally {
    switching = false;
  }
}

function refreshMenu() {
  Menu.setApplicationMenu(
    buildMenu({
      app,
      config,
      actions: {
        reload: () => mainWindow && mainWindow.reload(),
        switchMode: (mode) => switchMode(mode),
        zoom: (direction) => changeZoom(direction),
        resetZoom: () => applyZoom(1),
        openHelp,
        openAbout,
        openDataDir: () => shell.openPath(app.getPath('userData')),
        openLogs: () => {
          fs.mkdirSync(getLogDir(), { recursive: true });
          return shell.openPath(getLogDir());
        },
        clearData,
        openExternal,
        quit: () => app.quit(),
      },
    })
  );
}

function openHelp() {
  if (helpWindow && !helpWindow.isDestroyed()) {
    helpWindow.show();
    helpWindow.focus();
    return;
  }
  helpWindow = new BrowserWindow({
    width: 980,
    height: 800,
    minWidth: 720,
    minHeight: 520,
    parent: mainWindow && !mainWindow.isDestroyed() ? mainWindow : undefined,
    title: '使用说明 - ' + APP_TITLE,
    backgroundColor: '#0b0d12',
    autoHideMenuBar: true,
    icon: iconOption(),
    webPreferences: {
      preload: PRELOAD,
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      spellcheck: false,
    },
  });
  helpWindow.removeMenu();
  installNavigationGuards(helpWindow.webContents);
  helpWindow.loadFile(path.join(__dirname, 'help.html'));
  helpWindow.once('ready-to-show', () => helpWindow.show());
  helpWindow.on('closed', () => {
    helpWindow = null;
  });
}

function openAbout() {
  const build = readBuildInfo();
  const lines = [
    `${APP_TITLE} ${app.getVersion()}`,
    '',
    '非官方本地封装：界面与设备协议来自飞傲官方 Web 版。',
    '本项目只解决“本地启动 + 设备权限自动授权 + 离线静态资源”，',
    '不修改、不破解、不绕过任何官方账号或设备校验逻辑。',
    '',
    `Electron ${process.versions.electron} / Chromium ${process.versions.chrome}`,
    `Node.js ${process.versions.node}`,
    `本地站点：${build && build.mirroredAt ? '镜像于 ' + build.mirroredAt : '随安装包分发'}`,
    `数据目录：${app.getPath('userData')}`,
    '',
    'FiiO Control Web 前端资源版权归飞傲（FiiO）所有。',
    '请遵守飞傲官网服务条款；使用本工具造成的风险由使用者自行承担。',
  ];
  dialog.showMessageBox(mainWindow && !mainWindow.isDestroyed() ? mainWindow : null, {
    type: 'info',
    title: '关于 ' + APP_TITLE,
    message: `${APP_TITLE} ${app.getVersion()}`,
    detail: lines.join('\n'),
    buttons: ['确定', '打开数据目录'],
    defaultId: 0,
    cancelId: 0,
    noLink: true,
  }).then(({ response }) => {
    if (response === 1) shell.openPath(app.getPath('userData'));
  });
}

async function clearData() {
  const parent = mainWindow && !mainWindow.isDestroyed() ? mainWindow : null;
  const result = await dialog.showMessageBox(parent, {
    type: 'warning',
    title: '清空本地缓存',
    message: '确定要清空本地缓存和登录状态吗？',
    detail:
      '将清除 Cookie、localStorage、IndexedDB 和 HTTP 缓存。\n' +
      '下次需要重新登录飞傲账号；设备控制功能不受影响。',
    buttons: ['取消', '清空并重新加载'],
    defaultId: 0,
    cancelId: 0,
    noLink: true,
  });
  if (result.response !== 1) return;
  try {
    await session.defaultSession.clearCache();
    await session.defaultSession.clearStorageData();
    config.set('lastHid', null);
    config.set('lastSerial', null);
    log('已清空本地缓存与登录状态');
  } catch (err) {
    log(`清空缓存失败: ${err.message}`);
  }
  if (mainWindow && !mainWindow.isDestroyed()) mainWindow.reload();
}

async function maybeFirstRun() {
  if (SMOKE || !config.get('firstRun')) return;
  config.set('firstRun', false);
  const result = await dialog.showMessageBox(mainWindow, {
    type: 'info',
    title: '首次使用',
    message: `欢迎使用 ${APP_TITLE}（本地版）`,
    detail:
      '这是飞傲官方网页版的非官方本地封装，双击即可启动，不依赖浏览器。\n\n' +
      '使用步骤：\n' +
      '1. 用 USB 数据线把 FiiO 设备连接到电脑；\n' +
      '2. 在页面中点击“连接设备”；\n' +
      '3. 如果系统弹出设备选择框，选择你的 FiiO 设备即可。\n\n' +
      '设备控制使用 WebHID / Web Serial，本程序已经自动处理设备权限。',
    buttons: ['开始使用', '查看使用说明'],
    defaultId: 0,
    cancelId: 0,
    noLink: true,
  });
  if (result.response === 1) openHelp();
}

async function handleLoadFailure(code, description, url) {
  log(`页面加载失败: code=${code} desc=${description} url=${url}`);
  if (SMOKE) return;
  if (!mainWindow || mainWindow.isDestroyed()) return;
  if (Date.now() - lastLoadErrorAt < 3000) return;
  lastLoadErrorAt = Date.now();

  const { response } = await dialog.showMessageBox(mainWindow, {
    type: 'error',
    title: '页面加载失败',
    message: '无法加载 FIIO Control Web 页面',
    detail:
      `${description}（${code}）\n${url}\n\n` +
      '本地模式：请确认安装目录没有被杀毒软件隔离；\n' +
      '在线模式：请检查网络或代理设置。',
    buttons: ['重试', '切换到本地模式', '切换到在线模式', '退出'],
    defaultId: 0,
    cancelId: 3,
    noLink: true,
  });
  if (response === 0) mainWindow.reload();
  else if (response === 1) switchMode('local');
  else if (response === 2) switchMode('online');
  else app.quit();
}

function installSerialDebug(contents) {
  const patch = `(() => {
    try {
      const proto = window.SerialPort && window.SerialPort.prototype;
      if (proto && !proto.__fiioDebugPatched) {
        proto.__fiioDebugPatched = true;
        const originalOpen = proto.open;
        proto.open = function (options) {
          console.log('[fiio-debug] serial.open ' + JSON.stringify(options || {}));
          return originalOpen.call(this, options).then((result) => {
            console.log('[fiio-debug] serial.open OK');
            return result;
          }).catch((error) => {
            console.error('[fiio-debug] serial.open FAIL ' + (error && error.name) + ': ' + (error && error.message));
            throw error;
          });
        };
      }
      const serial = navigator.serial;
      if (serial && !serial.__fiioDebugPatched) {
        serial.__fiioDebugPatched = true;
        const originalRequestPort = serial.requestPort.bind(serial);
        serial.requestPort = function (options) {
          console.log('[fiio-debug] requestPort ' + JSON.stringify(options || {}));
          return originalRequestPort(options).then((port) => {
            console.log('[fiio-debug] requestPort OK ' + JSON.stringify(port.getInfo ? port.getInfo() : {}));
            return port;
          }).catch((error) => {
            console.error('[fiio-debug] requestPort FAIL ' + (error && error.name) + ': ' + (error && error.message));
            throw error;
          });
        };
      }
    } catch (error) {
      console.error('[fiio-debug] patch failed ' + (error && error.message));
    }
  })();`;
  contents.executeJavaScript(patch, true).catch((error) => log(`串口调试补丁注入失败: ${error.message}`));
}

function installEnhance(contents) {
  try {
    if (!/^http:\/\/127\.0\.0\.1:\d+\//.test(contents.getURL())) return;
    const code = fs.readFileSync(ENHANCE_SCRIPT, 'utf8');
    contents.executeJavaScript(code, true).catch((error) => log(`本地增强注入失败: ${error.message}`));
  } catch (error) {
    log(`读取本地增强脚本失败: ${error.message}`);
  }
}

function createWindow() {
  const bounds = resolveBounds();
  const saved = config.get('windowBounds') || {};

  mainWindow = new BrowserWindow({
    ...bounds,
    minWidth: 1000,
    minHeight: 680,
    show: false,
    title: APP_TITLE,
    backgroundColor: '#0b0d12',
    icon: iconOption(),
    autoHideMenuBar: false,
    webPreferences: {
      preload: PRELOAD,
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webviewTag: false,
      spellcheck: false,
      backgroundThrottling: false,
    },
  });

  mainWindow.setMenuBarVisibility(true);

  mainWindow.on('page-title-updated', (event) => event.preventDefault());
  mainWindow.on('resize', scheduleBoundsSave);
  mainWindow.on('move', scheduleBoundsSave);
  mainWindow.on('close', saveBounds);
  mainWindow.on('closed', () => {
    log('窗口已关闭');
    mainWindow = null;
  });

  mainWindow.webContents.on('did-finish-load', () => {
    if (mainWindow && !mainWindow.isDestroyed()) {
      const contents = mainWindow.webContents;
      contents.setZoomFactor(Number(config.get('zoomFactor')) || 1);
      // setVisualZoomLevelLimits 返回 Promise；首帧可能尚未创建，忽略即可。
      Promise.resolve(contents.setVisualZoomLevelLimits(1, 1)).catch(() => {});
      if (SERIAL_DEBUG) installSerialDebug(contents);
      installEnhance(contents);
      lastLoadErrorAt = 0;
    }
  });

  mainWindow.webContents.on('will-prevent-unload', (event) => {
    // 官方页面注册了 beforeunload 确认；直接跳转 /other/compat 时会卡住。
    // 本应用没有需要保护的未保存表单，允许卸载。
    log('页面请求阻止卸载，已允许');
    event.preventDefault();
  });

  mainWindow.webContents.on('did-fail-load', (_event, code, description, url, isMainFrame) => {
    if (!isMainFrame || code === -3) return; // -3 = ERR_ABORTED（正常切换页面）
    handleLoadFailure(code, description, url);
  });

  mainWindow.webContents.on('render-process-gone', (_event, details) => {
    log(`渲染进程退出: ${details.reason} exitCode=${details.exitCode}`);
    if (SMOKE) return;
    dialog.showMessageBox(mainWindow, {
      type: 'error',
      title: '页面进程异常退出',
      message: '页面渲染进程意外退出',
      detail: `原因：${details.reason}（exitCode=${details.exitCode}）\n可以尝试重新载入页面。`,
      buttons: ['重新载入', '退出'],
      defaultId: 0,
      cancelId: 1,
      noLink: true,
    }).then(({ response }) => {
      if (response === 0 && mainWindow && !mainWindow.isDestroyed()) mainWindow.reload();
      else app.quit();
    });
  });

  mainWindow.once('ready-to-show', () => {
    if (!mainWindow || mainWindow.isDestroyed()) return;
    if (saved.maximized) mainWindow.maximize();
    if (SMOKE) mainWindow.showInactive();
    else mainWindow.show();
  });

  // 页面卡死时给用户一个明确的恢复入口。
  mainWindow.on('unresponsive', () => {
    if (SMOKE) return;
    dialog.showMessageBox(mainWindow, {
      type: 'warning',
      title: '页面无响应',
      message: 'FIIO Control Web 页面暂时无响应',
      detail: '可能是设备通信或网络请求卡住。可以等待，或重新载入页面。',
      buttons: ['继续等待', '重新载入'],
      defaultId: 1,
      cancelId: 0,
      noLink: true,
    }).then(({ response }) => {
      if (response === 1 && mainWindow && !mainWindow.isDestroyed()) mainWindow.reload();
    });
  });

  installNavigationGuards(mainWindow.webContents);
  attachDiagnostics(mainWindow.webContents, smokeState);
}

function setupSessionLogging() {
  const ses = session.defaultSession;

  ses.on('will-download', (_event, item) => {
    log(`开始下载: ${item.getFilename()} (${item.getTotalBytes()} bytes)`);
    item.once('done', (_doneEvent, state) => {
      log(`下载结束: ${item.getFilename()} state=${state} path=${item.getSavePath()}`);
    });
  });

  ses.on('certificate-error', (_event, _webContents, url, error) => {
    log(`证书错误: ${url} ${error}`);
  });
}

function isPrivateLanIPv4(value) {
  const parts = String(value || '').trim().split('.');
  if (parts.length !== 4) return false;
  const nums = parts.map((part) => Number(part));
  if (nums.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return false;
  if (nums[0] === 10) return true;
  if (nums[0] === 192 && nums[1] === 168) return true;
  if (nums[0] === 172 && nums[1] >= 16 && nums[1] <= 31) return true;
  return false;
}

function installIpcHandlers() {
  const { ipcMain } = require('electron');

  ipcMain.handle('link:connect', async (_event, host) => {
    const ip = String(host || '').trim();
    if (!isPrivateLanIPv4(ip)) return { ok: false, error: '请输入局域网 IP（例如 192.168.31.223）' };
    try {
      const status = await linkClient.connect(ip);
      config.set('wifiHost', ip);
      return { ok: true, status };
    } catch (err) {
      log(`FIIO Link 连接失败 ${ip}: ${err.message}`);
      return { ok: false, error: err.message || '连接失败' };
    }
  });

  ipcMain.handle('link:status', () => ({ ok: true, status: linkClient.snapshot() }));

  ipcMain.handle('link:disconnect', async () => {
    await linkClient.disconnect();
    return { ok: true, status: linkClient.snapshot() };
  });

  ipcMain.handle('link:set-volume', async (_event, value) => {
    const host = config.get('wifiHost') || '';
    try {
      // K17 在每次音量命令后可能短暂关闭 12100 监听；setVolume 内部会重连并重试，
      // 避免界面状态显示已连接、实际 socket 已被设备关闭时无法应用音量。
      if (!host) return { ok: false, error: '请先连接 K17 Wi-Fi' };
      const status = await linkClient.setVolume(value, undefined, host);
      return { ok: true, status };
    } catch (err) {
      log(`FIIO Link 音量设置失败: ${err.message}`);
      return { ok: false, error: err.message || '音量设置失败' };
    }
  });

  ipcMain.handle('app:info', () => ({
    ...appInfo,
    mode: config.get('mode'),
    version: app.getVersion(),
    electron: process.versions.electron,
    chrome: process.versions.chrome,
    node: process.versions.node,
    platform: process.platform,
    arch: process.arch,
    packaged: app.isPackaged,
    userData: app.getPath('userData'),
  }));

  ipcMain.handle('app:switch-mode', (_event, mode) => {
    if (mode !== 'local' && mode !== 'online') return { ok: false, error: 'invalid mode' };
    switchMode(mode);
    return { ok: true };
  });

  ipcMain.handle('app:open-external', (_event, url) => {
    openExternal(String(url || ''));
    return { ok: true };
  });

  ipcMain.handle('app:open-data-dir', () => {
    shell.openPath(app.getPath('userData'));
    return { ok: true };
  });

  ipcMain.handle('app:open-logs', () => {
    fs.mkdirSync(getLogDir(), { recursive: true });
    shell.openPath(getLogDir());
    return { ok: true };
  });

  ipcMain.handle('app:quit', () => {
    app.quit();
    return { ok: true };
  });
}

function showLocalAssetWarning() {
  if (localAssetWarningShown || SMOKE) return;
  if (!httpErrors.length) return;
  localAssetWarningShown = true;
  const sample = httpErrors.slice(0, 8).map((item) => `${item.status} ${item.path}`).join('\n');
  dialog.showMessageBox(mainWindow, {
    type: 'warning',
    title: '本地资源不完整',
    message: `检测到 ${httpErrors.length} 个本地静态资源缺失`,
    detail:
      sample +
      (httpErrors.length > 8 ? `\n… 另有 ${httpErrors.length - 8} 个` : '') +
      '\n\n页面可能显示异常。请重新安装应用，或把日志目录中的 main.log 提供给开发者。',
    buttons: ['知道了'],
    noLink: true,
  });
}

async function bootstrap() {
  logger.init(getLogDir());
  log = logger.log;
  log(`=== ${APP_TITLE} 启动 ===`);
  log(`版本 ${app.getVersion()} | Electron ${process.versions.electron} | Chromium ${process.versions.chrome}`);
  log(`安装目录 ${__dirname} | 用户数据 ${app.getPath('userData')} | 打包=${app.isPackaged}`);

  config = new Config(path.join(app.getPath('userData'), 'config.json'));

  try {
    localServer = await startServer({
      siteRoot: SITE_ROOT,
      log,
      onHttpError: (pathname, status) => {
        httpErrors.push({ path: pathname, status });
        log(`本地静态资源缺失: ${status} ${pathname}`);
      },
    });
    log(`本地服务器已启动: ${localServer.url}`);
  } catch (err) {
    log(`本地服务器启动失败: ${err.stack || err.message}`);
    if (!SMOKE) {
      dialog.showErrorBox(
        '本地站点启动失败',
        `${err.message}\n\n程序将尝试以在线模式启动。`
      );
    }
    config.set('mode', 'online');
  }

  appInfo = {
    localUrl: localServer ? localServer.url : null,
    siteRoot: SITE_ROOT,
    build: readBuildInfo(),
  };

  const allowedOrigins = [OFFICIAL_ORIGIN];
  if (localServer) allowedOrigins.unshift(localServer.url);

  setupDeviceAccess({
    session: session.defaultSession,
    getWindow: () => mainWindow,
    allowedOrigins,
    config,
    log,
  });
  setupSessionLogging();
  installIpcHandlers();

  smokeState = {
    consoleErrors: [],
    preloadErrors: [],
    renderGone: [],
    loadFailures: [],
    httpErrors,
  };

  createWindow();
  refreshMenu();

  const startUrl = currentTargetUrl();
  log(`加载页面: ${startUrl}（模式=${config.get('mode')}）`);
  const loadStartedAt = Date.now();
  try {
    await mainWindow.loadURL(startUrl);
    log(`首次页面加载完成: ${Date.now() - loadStartedAt}ms`);
  } catch (err) {
    log(`首次加载失败: ${err.message}`);
  }

  if (SMOKE) {
    const exitCode = await runSmoke({
      app,
      win: mainWindow,
      baseUrl: localServer ? localServer.url : null,
      state: smokeState,
      log,
      outDir: process.env.FIIO_SMOKE_OUT || path.join(process.cwd(), '_check', 'smoke'),
    });
    app.exit(exitCode);
    return;
  }

  showLocalAssetWarning();
  maybeFirstRun();
}

function setupSingleInstance() {
  if (SMOKE) return;
  const gotLock = app.requestSingleInstanceLock();
  if (!gotLock) {
    app.quit();
    return;
  }
  app.on('second-instance', () => {
    if (!mainWindow) return;
    if (mainWindow.isMinimized()) mainWindow.restore();
    mainWindow.show();
    mainWindow.focus();
  });
}

setupSingleInstance();

app.setAppUserModelId('com.local.fiio.control.web');

app.whenReady().then(bootstrap).catch((err) => {
  logger.error(err && (err.stack || err.message));
  if (SMOKE) {
    app.exit(1);
    return;
  }
  dialog.showErrorBox('启动失败', String(err && (err.stack || err.message)));
  app.quit();
});

app.on('activate', () => {
  if (BrowserWindow.getAllWindows().length === 0) {
    createWindow();
    mainWindow.loadURL(currentTargetUrl()).catch((err) => log(`activate 加载失败: ${err.message}`));
    refreshMenu();
  }
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});

app.on('before-quit', () => {
  saveBounds();
  log('=== 退出 ===');
  if (localServer) {
    localServer.close().catch(() => {});
    localServer = null;
  }
});

app.on('web-contents-created', (_event, contents) => {
  contents.on('will-attach-webview', (event) => event.preventDefault());
});
