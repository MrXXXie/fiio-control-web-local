'use strict';

const { Menu } = require('electron');

/**
 * 构建应用菜单。所有真正动作通过 actions 注入，方便后续替换/测试。
 */
function buildMenu({ app, config, actions }) {
  const mode = config.get('mode');
  const isMac = process.platform === 'darwin';

  const template = [];

  if (isMac) {
    template.push({
      label: app.name,
      submenu: [
        { role: 'about', label: '关于 ' + app.name },
        { type: 'separator' },
        { role: 'services' },
        { type: 'separator' },
        { role: 'hide' },
        { role: 'hideOthers' },
        { role: 'unhide' },
        { type: 'separator' },
        { role: 'quit', label: '退出' },
      ],
    });
  }

  template.push({
    label: '文件(&F)',
    submenu: [
      {
        label: '重新加载页面',
        accelerator: 'CmdOrCtrl+R',
        click: () => actions.reload(),
      },
      { type: 'separator' },
      {
        label: '打开官方网页版',
        click: () => actions.openExternal('https://fiiocontrol.fiio.com/welcome'),
      },
      {
        label: '打开数据目录',
        click: () => actions.openDataDir(),
      },
      {
        label: '打开日志目录',
        click: () => actions.openLogs(),
      },
      { type: 'separator' },
      {
        label: '退出',
        accelerator: isMac ? 'Cmd+Q' : 'Alt+F4',
        click: () => actions.quit(),
      },
    ],
  });

  template.push({
    label: '模式(&M)',
    submenu: [
      {
        label: '本地页面（推荐，离线可用）',
        type: 'radio',
        checked: mode === 'local',
        click: () => actions.switchMode('local'),
      },
      {
        label: '官方在线页面',
        type: 'radio',
        checked: mode === 'online',
        click: () => actions.switchMode('online'),
      },
      { type: 'separator' },
      {
        label: '说明：两种模式共用同一套设备权限设置',
        enabled: false,
      },
    ],
  });

  template.push({
    label: '视图(&V)',
    submenu: [
      {
        label: '放大',
        accelerator: 'CmdOrCtrl+=',
        click: () => actions.zoom(1),
      },
      {
        label: '缩小',
        accelerator: 'CmdOrCtrl+-',
        click: () => actions.zoom(-1),
      },
      {
        label: '重置缩放',
        accelerator: 'CmdOrCtrl+0',
        click: () => actions.resetZoom(),
      },
      { type: 'separator' },
      {
        label: '全屏',
        accelerator: isMac ? 'Ctrl+Cmd+F' : 'F11',
        click: () => {
          const win = require('electron').BrowserWindow.getFocusedWindow();
          if (win) win.setFullScreen(!win.isFullScreen());
        },
      },
      { type: 'separator' },
      { role: 'toggleDevTools', label: '开发者工具' },
    ],
  });

  template.push({
    label: '帮助(&H)',
    submenu: [
      {
        label: '使用说明',
        accelerator: 'F1',
        click: () => actions.openHelp(),
      },
      {
        label: '官方兼容性列表',
        click: () => actions.openExternal('https://fiiocontrol.fiio.com/other/compat'),
      },
      {
        label: '飞傲官网',
        click: () => actions.openExternal('https://www.fiio.com'),
      },
      { type: 'separator' },
      {
        label: '清空本地缓存…',
        click: () => actions.clearData(),
      },
      { type: 'separator' },
      {
        label: '关于 ' + app.name,
        click: () => actions.openAbout(),
      },
    ],
  });

  return Menu.buildFromTemplate(template);
}

module.exports = { buildMenu };
