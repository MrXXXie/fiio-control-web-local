# FIIO Control Web 本地桌面版

将飞傲官方网页版 **FIIO CONTROL WEB** 封装为 Windows 本地桌面应用，镜像官方前端资源，保留 WebHID / Web Serial 设备控制能力，便于离线启动和本地使用。

> 本项目为非官方本地封装，与飞傲（FiiO）官方无隶属关系。FIIO、FIIO CONTROL WEB 及页面素材版权归飞傲所有；本项目仅用于个人学习与本地使用，请勿用于商业分发。

## 功能

- 本地镜像官方页面，断网可用；
- WebHID 支持 FIIO USB 设备，Web Serial 支持 K17 / K15 / K19 等串口机型；
- 自动选择唯一串口，完成授权后进入设备控制界面；
- 安装向导支持自定义安装位置；
- 保留官方在线页面切换、窗口状态和本地日志。

## 系统要求

- Windows 10 / 11 x64
- 约 300 MB 可用磁盘空间
- 可用的 USB 数据线（仅充电线可能无法识别设备）
- 无需管理员权限即可安装到当前用户目录

## 获取与安装

安装包发布在仓库 **Releases** 页面，当前稳定版本为 **v1.0.2**：

- `FIIO-Control-Web-1.0.2-setup.exe`：安装版，支持自定义安装目录
- `FIIO-Control-Web-1.0.2-portable.exe`：便携版
- `FIIO-Control-Web-1.0.2-SHA256.txt`：SHA-256 校验值

安装步骤：

1. 下载 `FIIO-Control-Web-1.0.2-setup.exe`。
2. 选择“仅为我安装”或“为使用这台电脑的任何人安装”。
3. 在“选定安装位置”页点“浏览…”选择目录，或使用默认目录。
4. 完成安装后从桌面或开始菜单启动 **FIIO Control Web**。

> 如果 Windows SmartScreen 提示未知发布者，请先确认安装包来自本仓库 Releases，并核对 SHA-256；确认无误后再选择“更多信息 → 仍要运行”。

## 使用方式

1. 使用 USB 数据线将 FIIO 设备连接到电脑。
2. 打开 **FIIO Control Web**。
3. 在欢迎页点“连接设备”：
   - USB 音频设备选择“USB”；
   - K17 / K15 / K19 等串口机型选择“串行端口”。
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
- USB / 串口机型以官方页面“连接方式”列表为准。
- 不同固件版本的页面行为可能不同；如设备无法识别，请先确认官方网页版能否正常连接。

## 本地开发与构建

```powershell
npm install
npm start          # 开发运行
npm run mirror      # 重新镜像官方站点
npm run smoke       # 页面与设备 API 自检
npm run dist:nsis   # 生成安装包
npm run dist:portable
```

构建时如终端继承了 `ELECTRON_RUN_AS_NODE=1`，请先清除该环境变量。

说明：

- NSIS 在中文输出路径下可能失败；如遇 `makensis` 错误，请把 `directories.output` 改到纯 ASCII 路径。
- 便携版在部分超长中文路径下可能触发 NSIS 临时文件错误，推荐使用安装版。
- 安装包体积较大，仓库不直接存放二进制；请通过 Releases 获取。

## 安全说明

- 渲染进程启用 `contextIsolation`、`sandbox`，关闭 `nodeIntegration`；
- 本地服务仅绑定 `127.0.0.1`，校验 Host / Origin，限制代理路径并拒绝路径穿越；
- 页面资源全部来自本地镜像，未启用 Electron `remote` 模块；
- WebHID 仅自动授权 FIIO 厂商 ID；串口只在用户选择后短时授权。

## 已知限制

- 本地构建在部分电脑上可能触发 SmartScreen；请只从本仓库 Releases 下载并核对 SHA-256。
- 官方页面依赖的设备协议可能随固件更新变化；本项目不修改固件。
- 便携版对路径长度较敏感，推荐使用安装版。

## 免责声明

本项目为个人学习与本地使用而制作，与飞傲（FiiO）官方无关。使用本程序造成的设备设置变化、数据丢失或硬件风险由使用者自行承担。请勿将本项目用于商业分发或冒充官方软件。

## 许可证

MIT License。第三方页面资源、商标和素材版权归其各自权利人所有。
