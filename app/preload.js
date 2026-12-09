'use strict';

/**
 * 最小化 preload：只暴露几个明确的白名单方法，不把 Node.js / ipcRenderer 原始对象交给页面。
 * 本地页面和官方页面都会加载这个 preload；能力仅限“查询信息、切换模式、打开目录/外链、退出”。
 */

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('fiioLocal', {
  isLocalBuild: true,
  getInfo: () => ipcRenderer.invoke('app:info'),
  switchMode: (mode) => ipcRenderer.invoke('app:switch-mode', mode),
  openExternal: (url) => ipcRenderer.invoke('app:open-external', url),
  openDataDir: () => ipcRenderer.invoke('app:open-data-dir'),
  openLogs: () => ipcRenderer.invoke('app:open-logs'),
  quit: () => ipcRenderer.invoke('app:quit'),
  link: {
    connect: (host) => ipcRenderer.invoke('link:connect', host),
    status: () => ipcRenderer.invoke('link:status'),
    setVolume: (value) => ipcRenderer.invoke('link:set-volume', value),
    disconnect: () => ipcRenderer.invoke('link:disconnect'),
  },
});
