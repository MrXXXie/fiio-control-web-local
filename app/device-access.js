'use strict';

/**
 * Electron 设备权限与设备选择。
 *
 * Chromium 在网页里调用 navigator.hid.requestDevice() / navigator.serial.requestPort()
 * 时，浏览器会弹出选择框；Electron 不会，需要主进程响应
 * session 的 select-hid-device / select-serial-port 事件。
 *
 * 这里的策略：
 *  - 只对本应用（127.0.0.1 本地页面）和飞傲官方站点放行 HID / 串口；
 *  - 只有一个匹配设备时自动选择；
 *  - 多个设备时弹出原生选择框，并记住上次选择；
 *  - 自动授予已选择设备的持久权限，避免每次刷新都重新授权。
 */

const { dialog } = require('electron');

// 官方前端 uGe 过滤器里出现的厂商 ID（0x2972 = 飞傲）
const FIIO_HID_VENDOR_IDS = new Set([0x2972, 0x3302, 0x0a12, 0x0666, 0x31b2]);

const SAFE_PERMISSIONS = new Set([
  'fullscreen',
  'clipboard-sanitized-write',
  'notifications',
  'pointerLock',
  'keyboardLock',
]);

function toOrigin(value) {
  try {
    return new URL(value).origin;
  } catch {
    return null;
  }
}

function hex4(n) {
  return '0x' + Number(n || 0).toString(16).toUpperCase().padStart(4, '0');
}

function describeHid(device) {
  return `${device.name || 'HID 设备'} (${hex4(device.vendorId)}:${hex4(device.productId)})`;
}

function describeSerial(port) {
  const name = port.displayName || port.portName || '串行端口';
  return port.portName && port.displayName && port.portName !== port.displayName
    ? `${name} [${port.portName}]`
    : name;
}

function showPicker(win, { title, message, detail, items, cancelLabel = '取消' }) {
  const shown = items.slice(0, 8);
  const buttons = shown.map((item, index) => `${index + 1}. ${item.label}`).concat(cancelLabel);
  const extra = items.length > shown.length
    ? `\n\n（设备较多，仅显示前 ${shown.length} 个；可拔掉不用的设备后重试。）`
    : '';
  const result = dialog.showMessageBoxSync(win && !win.isDestroyed() ? win : null, {
    type: 'question',
    title,
    message,
    detail: detail + extra,
    buttons,
    defaultId: 0,
    cancelId: buttons.length - 1,
    noLink: true,
  });
  if (result < 0 || result >= shown.length) return null;
  return shown[result].value;
}

function chooseHidDevice(win, deviceList, config, log) {
  if (!deviceList.length) return null;

  const preferred = deviceList.filter((d) => FIIO_HID_VENDOR_IDS.has(d.vendorId));
  const pool = preferred.length ? preferred : deviceList;
  const saved = config.get('lastHid');

  if (saved) {
    const remembered = pool.find(
      (d) => d.vendorId === saved.vendorId && d.productId === saved.productId
    );
    if (remembered) {
      log(`自动选择上次使用的 HID 设备: ${describeHid(remembered)}`);
      return remembered;
    }
  }

  if (pool.length === 1) {
    const only = pool[0];
    log(`自动选择唯一 HID 设备: ${describeHid(only)}`);
    config.set('lastHid', { vendorId: only.vendorId, productId: only.productId, name: only.name });
    return only;
  }

  log(`检测到 ${pool.length} 个 HID 设备，等待用户选择`);
  const picked = showPicker(win, {
    title: '选择要连接的设备',
    message: '检测到多个 HID 设备',
    detail: '请选择 FIIO Control 要连接的设备：',
    items: pool.map((d) => ({ label: describeHid(d), value: d })),
  });

  if (picked) {
    config.set('lastHid', { vendorId: picked.vendorId, productId: picked.productId, name: picked.name });
    log(`用户选择 HID 设备: ${describeHid(picked)}`);
  } else {
    log('用户取消了 HID 设备选择');
  }
  return picked;
}

function chooseSerialPort(win, portList, config, log) {
  if (!portList.length) return null;

  const saved = config.get('lastSerial');
  if (saved) {
    const remembered = portList.find((p) => p.portName === saved.portName);
    if (remembered) {
      log(`自动选择上次使用的串口: ${describeSerial(remembered)}`);
      return remembered;
    }
  }

  if (portList.length === 1) {
    const only = portList[0];
    log(`自动选择唯一串口: ${describeSerial(only)}`);
    config.set('lastSerial', { portName: only.portName, displayName: only.displayName });
    return only;
  }

  log(`检测到 ${portList.length} 个串口，等待用户选择`);
  const picked = showPicker(win, {
    title: '选择串行端口',
    message: '检测到多个串行端口',
    detail: '请选择要连接设备的串行端口（通常为 USB 转串口 / CDC 设备）：',
    items: portList.map((p) => ({ label: describeSerial(p), value: p })),
  });

  if (picked) {
    config.set('lastSerial', { portName: picked.portName, displayName: picked.displayName });
    log(`用户选择串口: ${describeSerial(picked)}`);
  } else {
    log('用户取消了串口选择');
  }
  return picked;
}

function setupDeviceAccess({ session, getWindow, allowedOrigins, config, log }) {
  const origins = new Set(allowedOrigins.map(toOrigin).filter(Boolean));
  // 串口权限只在“用户刚刚选过端口”的短窗口内放行：
  //  - 不放行则 port.open() 会报 NetworkError（Chromium 会做设备权限检查）；
  //  - 一直放行则 getPorts() 会暴露机器上所有 COM 口，页面会误判并自动连接。
  let serialPermissionUntil = 0;
  const isAllowedOrigin = (origin) => {
    const normalized = toOrigin(origin);
    return !!normalized && origins.has(normalized);
  };
  const originOf = (requestingOrigin, details) =>
    requestingOrigin || (details && details.securityOrigin) || '';

  session.setPermissionCheckHandler((webContents, permission, requestingOrigin, details) => {
    const origin = originOf(requestingOrigin, details);
    if (permission === 'hid' || permission === 'serial' || permission === 'usb') {
      return isAllowedOrigin(origin);
    }
    if (SAFE_PERMISSIONS.has(permission)) {
      return isAllowedOrigin(origin);
    }
    return false;
  });

  session.setPermissionRequestHandler((webContents, permission, callback, details) => {
    const origin = originOf(details && details.requestingUrl, details);
    const allowed =
      (permission === 'hid' || permission === 'serial' || permission === 'usb' || SAFE_PERMISSIONS.has(permission)) &&
      isAllowedOrigin(origin);
    if (permission === 'hid' || permission === 'serial' || permission === 'usb') {
      log(`网页请求 ${permission} 权限: ${origin || '未知来源'} -> ${allowed ? '允许' : '拒绝'}`);
    }
    callback(allowed);
  });

  session.setDevicePermissionHandler((details) => {
    if (!isAllowedOrigin(details.origin)) {
      log(`拒绝非受信来源的设备权限: ${details.origin}`);
      return false;
    }

    // HID 只放行飞傲及其已知音频芯片厂商；页面自身也会按 vendorId 过滤。
    // 串口不能在这里放行：否则 getPorts() 会暴露机器上所有 COM 口，
    // 页面会误判“已连接设备”并自动弹出连接框。
    if (details.deviceType === 'hid') {
      const allowed = FIIO_HID_VENDOR_IDS.has(details.vendorId);
      if (allowed) {
        log(`授予飞傲 HID 设备权限: ${hex4(details.vendorId)}:${hex4(details.productId)}`);
      } else {
        log(`拒绝非飞傲 HID 设备权限: ${hex4(details.vendorId)}:${hex4(details.productId)}`);
      }
      return allowed;
    }
    if (details.deviceType === 'serial') {
      const allowed = Date.now() <= serialPermissionUntil;
      const device = details.device || {};
      log(`serial 权限检查: ${allowed ? '允许' : '拒绝'} portId=${device.portId || ''} portName=${device.portName || ''}`);
      return allowed;
    }
    return false;
  });

  session.on('select-hid-device', (event, details, callback) => {
    event.preventDefault();
    const list = (details.deviceList || []).filter(Boolean);
    log(`select-hid-device: 收到 ${list.length} 个候选设备`);
    const picked = chooseHidDevice(getWindow(), list, config, log);
    callback(picked ? picked.deviceId : '');
  });

  session.on('hid-device-added', (_event, device) => {
    log(`HID 设备插入: ${describeHid(device)}`);
  });
  session.on('hid-device-removed', (_event, device) => {
    log(`HID 设备移除: ${describeHid(device)}`);
  });

  session.on('select-serial-port', (event, portList, webContents, callback) => {
    event.preventDefault();
    const list = (portList || []).filter(Boolean);
    log(`select-serial-port: 收到 ${list.length} 个候选端口`);
    log(`串口候选详情: ${JSON.stringify(list.map((p) => ({
      portId: p.portId,
      portName: p.portName,
      displayName: p.displayName,
      vendorId: p.vendorId,
      productId: p.productId,
      serialNumber: p.serialNumber,
    })))}`);
    const picked = chooseSerialPort(getWindow(), list, config, log);
    if (picked) {
      // 给紧随其后的 port.open() 一个明确的权限窗口；枚举 getPorts() 时窗口已过期。
      serialPermissionUntil = Date.now() + 10000;
      log(`串口选择回调: portId=${picked.portId} portName=${picked.portName}`);
    }
    callback(picked ? picked.portId : '');
  });

  session.on('serial-port-added', (_event, port) => {
    log(`串口插入: ${describeSerial(port)}`);
  });
  session.on('serial-port-removed', (_event, port) => {
    log(`串口移除: ${describeSerial(port)}`);
  });

  // 官方网页未使用 WebUSB；保留一个兜底，避免未来版本加功能时直接失败。
  session.on('select-usb-device', (event, details, callback) => {
    event.preventDefault();
    const list = (details.deviceList || []).filter(Boolean);
    log(`select-usb-device: 收到 ${list.length} 个候选设备`);
    const picked = showPicker(getWindow(), {
      title: '选择 USB 设备',
      message: '检测到多个 USB 设备',
      detail: '请选择要连接的 USB 设备：',
      items: list.map((d) => ({
        label: `${d.name || 'USB 设备'} (${hex4(d.vendorId)}:${hex4(d.productId)})`,
        value: d,
      })),
    });
    callback(picked ? picked.deviceId : '');
  });
}

module.exports = { setupDeviceAccess, FIIO_HID_VENDOR_IDS };
