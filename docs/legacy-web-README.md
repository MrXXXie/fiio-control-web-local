> 历史档案：以下为旧 Web 版在 2026-12-16 的说明，不代表 2.2.2 的功能或当前默认分支状态。旧 1.0.5 实验仍为撤回状态。

# FIIO Control Web 本地桌面版

将飞傲官方网页版 **FIIO CONTROL WEB** 封装为 Windows 本地桌面应用，镜像官方前端资源，保留 WebHID / Web Serial 设备控制能力，便于离线启动和本地使用。

> 本项目为非官方本地封装，与飞傲（FiiO）官方无隶属关系。FIIO、FIIO CONTROL WEB 及页面素材版权归飞傲所有；本项目仅用于个人学习与本地使用，请勿用于商业分发。

> **版本状态（2026-12-16）**：`main` 当前稳定版本为 **v1.0.4**。原 1.0.5 的 K17 Wi‑Fi 音量写入实验已因设备掉线 / 输入通道重置而撤回；该实验仅保留在 `archive/v1.0.5-wifi-volume` 分支（对应标签 `v1.0.5-withdrawn`）供追溯，**请勿作为发行版使用**。

## 项目简介

FIIO CONTROL WEB 是飞傲提供的浏览器端设备控制页面，通常依赖在线资源与浏览器设备权限。本项目将其封装为独立的 Windows 桌面程序，主要解决以下问题：

- 官方页面资源加载受网络影响，离线时无法使用；
- 浏览器对 WebHID / Web Serial 的授权流程不一致；
- 每次使用都需要手动打开浏览器并重新授权设备；
- 桌面场景下缺少窗口记忆、快捷键和本地日志。

程序内置官方前端资源镜像，通过本地 HTTP 服务加载页面，并在 Electron 主进程中完成设备权限代理、API 代理、窗口状态保存和日志记录。页面与官方版本保持一致，不修改设备固件，也不上传用户数据。

## 功能特性

- **本地资源镜像**：静态页面、脚本、样式和图片从本地加载，断网可用。
- **WebHID / Web Serial**：支持 FIIO USB 设备与 K17/K15/K19 等串口机型。
- **自动设备授权**：HID 仅授予 FIIO 厂商 ID；串口仅对用户选中的端口开启短时授权。
- **官方页面兼容**：保留官方在线模式，可在菜单中切换本地页面 / 官方在线页面。
- **本地 API 代理**：仅代理官方页面需要的接口路径，并校验 Host、Origin 和路径。
- **窗口与日志**：记住窗口位置、缩放和上次使用的串口；日志写入用户数据目录。
- **安装目录可选**：安装向导支持自定义安装位置，不强制写入系统目录。
- **本地增强（1.0.4）**：隐藏“官方推荐 / 设备固件在线更新 / License”入口，支持自定义壁纸与 K17 本地控制中心；音量、工作模式、本地播放、多媒体服务等官方 Web 未开放的接口只做说明，不发送未知设备命令。

### 本地增强说明

1.0.4 起，本地页面会在右下角显示“本地增强”按钮：

- **自定义壁纸**：选择本地图片，自动压缩后保存在浏览器本地存储（不上传）；可调透明度与模糊。
- **控制中心**：提供均衡器、设备设置的快捷入口，并显示设备连接状态。
- **界面精简**：隐藏均衡器侧栏“官方推荐”、配置页“设备固件在线更新”卡片、其它页“License”标签；只隐藏入口，不修改官方页面逻辑。
- **能力边界**：官方 Web 版没有公开音量、工作模式、本地播放、多媒体服务的控制接口；这些按钮会提示使用官方 App 或设备本体，不会伪造控制命令。

## 系统要求

- Windows 10 / 11 x64
- 约 300 MB 可用磁盘空间
- 可用的 USB 数据线（仅充电线可能无法识别设备）
- 无需管理员权限即可安装到当前用户目录

## 获取与安装

当前稳定源码为标签 **v1.0.4**。其未签名安装包 / 便携版位于本地 `产出` 目录（二进制不入库），发行说明见 `产出/RELEASE-v1.0.4.md`，校验值见 `产出/SHA256.txt`。仓库 Releases 页面上公开的旧稳定包仍为 **v1.0.2**：

- `FIIO-Control-Web-1.0.2-setup.exe`：安装版，支持自定义安装目录
- `FIIO-Control-Web-1.0.2-portable.exe`：便携版，解压即用
- `FIIO-Control-Web-1.0.2-SHA256.txt`：安装包与便携版的 SHA-256

安装步骤：

1. 下载 `FIIO-Control-Web-1.0.2-setup.exe`。
2. 双击运行，选择“仅为我安装”或“为使用这台电脑的任何人安装”。
3. 在“选定安装位置”页点“浏览…”选择目录，或使用默认目录。
4. 完成安装后，从桌面或开始菜单启动 **FIIO Control Web**。

> 如果 Windows SmartScreen 提示未知发布者，请先确认安装包来自本仓库 Releases，并核对 SHA-256；确认无误后再选择“更多信息 → 仍要运行”。

## 使用方式

1. 使用 USB 数据线将 FIIO 设备连接到电脑。
2. 打开 **FIIO Control Web**。
3. 在欢迎页点“连接设备”：
   - USB 音频设备选择“USB”；
   - K17/K15/K19 等串口机型选择“串行端口”。
4. 程序会自动选中唯一串口（例如 `USB Single Serial (COM5)`），完成授权后进入设备页面。

程序默认使用本地镜像；菜单“模式”可以切换“本地页面 / 官方在线页面”。

### 数据目录

```text
%APPDATA%\FIIO Control Web
```

包含配置、日志、窗口位置和 Chromium 缓存。卸载程序默认不删除该目录；需要彻底清理时手动删除。

### 卸载

设置 → 应用 → 已安装的应用 → **FIIO Control Web** → 卸载；或运行安装目录下的 `Uninstall FIIO Control Web.exe`。

## 兼容设备

- 已实测：**FIIO K17**（CH343 USB 串口，VID `0x1A86`，PID `0x55D3`）。
- USB 机型：以官方页面“连接方式”中列出的型号为准。
- 串口机型：K17 / K15 / K19 / K17 R2R 等官方页面标注为“串行端口”的设备。
- 不同固件版本的页面行为可能不同；如设备无法识别，请先确认官方网页版能否正常连接。

## 技术架构

```text
app/
  main.js            Electron 主进程、窗口、菜单、导航守卫
  preload.js         contextBridge 暴露的最小 API
  server.js          本地 HTTP 服务、静态资源、API 代理、安全响应头
  device-access.js   WebHID / Web Serial 权限与端口选择
  enhance.js         本地页面增强（隐藏入口、壁纸、控制中心）
  config.js          配置持久化
  logger.js          文件日志
site/                官方前端资源镜像
tools/
  mirror_site.js     官方站点镜像脚本
  harden_app.js      发布前代码混淆
  smoke.js / smoke  自动冒烟验证与 CDP 辅助
build/               图标等构建资源
```

- 渲染进程启用 `contextIsolation`、`sandbox`，关闭 `nodeIntegration`。
- 本地服务仅绑定 `127.0.0.1`，校验 Host / Origin，限制代理路径并拒绝路径穿越。
- 页面资源全部来自本地镜像；未启用 Electron `remote` 模块。

## 本地开发

```powershell
npm install
npm start          # 开发运行
npm run smoke      # 页面与设备 API 冒烟自检
npm run mirror      # 重新镜像官方站点
```

构建前请确保终端没有继承 `ELECTRON_RUN_AS_NODE=1`，否则 Electron 会以 Node 模式启动：

```powershell
Remove-Item Env:ELECTRON_RUN_AS_NODE -ErrorAction SilentlyContinue
```

## 构建安装包

```powershell
npm run dist:nsis       # NSIS 安装包
npm run dist:portable   # 便携版
npx electron-builder --win nsis portable
```

加固构建：

```powershell
npm run harden
npx electron-builder --config electron-builder.hardened.json --win nsis portable --publish never
```

说明：

- NSIS 在包含中文的输出路径下可能失败；如遇 `makensis` 错误，请把 `directories.output` 改到纯 ASCII 路径。
- 便携版在部分超长中文路径下会触发 NSIS 临时文件错误，优先使用安装版。
- 安装包体积较大，仓库不直接存放二进制；请通过 Releases 获取。

## 分支与版本管理

- `main`：稳定线，当前基于标签 `v1.0.4`，只合入已验证的修改。
- `archive/v1.0.5-wifi-volume`：已撤回的 1.0.5「K17 Wi‑Fi 音量控制」实验存档（含当时的测试脚本），**不要发布或用于日常使用**。
- 标签：`v1.0.2`、`v1.0.4` 为历史版本；`v1.0.5-withdrawn` 仅标识撤回提交 `0d2df52`，不是可发布版本。
- 入库内容：源码、官方前端镜像、发行说明与 SHA-256 清单。
- 不入库内容：`node_modules/`、`dist*/`、`app_hardened/`、`_check/`、`产出/*.exe`、`产出/安装包/`、日志与本地证书（由 `.gitignore` 排除）。
- 发布流程：先跑语法检查 / 冒烟验证 → 更新版本号、`产出/SHA256.txt` 和 `产出/RELEASE-*.md` → 提交 → 打带说明的标签（如 `git tag -a v1.0.4 -m "..."`）；未验证的实验放独立分支，不移动稳定标签。

## 安全说明

源码主线包含 1.0.3 的进一步加固：

- 发布前对主进程、预加载、本地服务和设备权限模块做语义保持的 JavaScript 混淆；
- 使用 Electron Fuses 关闭 `RunAsNode`、`NodeOptions`、`NodeCliInspect` 等调试入口；
- 启用 ASAR 完整性校验与 `OnlyLoadAppFromAsar`；
- 本地服务限制来源、路径与响应头；
- 页面导航限制在本地地址与官方地址范围内，外部链接交给系统浏览器。

需要说明的是：客户端代码混淆和完整性校验只能提高逆向与篡改成本，不能把本地应用变成“不可破解”。拥有本机管理员权限的用户仍可替换程序或调试运行；本项目不承诺 DRM 级别的防护。

## 已知限制

- 本地构建在部分电脑上可能触发 SmartScreen；请只从本仓库 Releases 下载并核对 SHA-256。
- 官方页面依赖的设备协议可能随固件更新变化；本项目不修改固件。
- 便携版对路径长度较敏感，推荐使用安装版。
- 本项目不提供官方设备驱动；设备识别依赖 Windows 与飞傲驱动。

## 免责声明

本项目为个人学习与本地使用而制作，与飞傲（FiiO）官方无关。使用本程序造成的设备设置变化、数据丢失或硬件风险由使用者自行承担。请勿将本项目用于商业分发或冒充官方软件。

## 许可证

MIT License。第三方页面资源、商标和素材版权归其各自权利人所有。

