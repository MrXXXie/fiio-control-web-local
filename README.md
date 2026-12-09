# FIIO Control Web 本地桌面版 1.0.3

把飞傲官方网页版 **FIIO CONTROL WEB**（https://fiiocontrol.fiio.com/welcome）封装成可在 Windows 本地直接运行的桌面程序，内置官方前端资源镜像，保留 WebHID / Web Serial 设备控制能力。

> 非官方本地封装。FIIO、FIIO CONTROL WEB 及页面素材版权归飞傲（FiiO）所有；本项目仅用于个人本地使用，请勿用于商业分发。

- 版本：**1.0.3**
- 发布者：**FIIO Control Web Local**
- 联系邮箱：**noreply@localhost**
- 适用：Windows 10/11 x64
- 已实测设备：**FIIO K17**（USB 串口，COM5）

## 一、安装（可自定义目录）

安装包位于：

- 项目内：`产出\安装包\FIIO-Control-Web-1.0.3-setup.exe`
- 等价目录：`C:\FIIO-Control-Web-1.0.3-build\FIIO-Control-Web-1.0.3-setup.exe`

双击后按向导操作：

1. 选择“仅为我安装”或“为使用这台电脑的任何人安装”。
2. 点“下一步”，在“选定安装位置”页点“浏览…”选择自己的目录（默认 `D:\Program Files\` 或 `%LOCALAPPDATA%\Programs\FIIO Control Web`）。
3. 继续“安装”，完成后会创建桌面和开始菜单快捷方式。

安装包已使用 `FIIO Control Web Local` 自签名证书签名，`Get-AuthenticodeSignature` 验证为 **Valid**。本机已导入该证书；其他电脑首次运行如显示“未知发布者”，可导入随包的 `FIIO-Control-Web-Local.cer`（见文末）。

## 二、使用

1. 用 USB 数据线把 FIIO 设备连接到电脑。
2. 打开 **FIIO Control Web**。
3. 在页面点“连接设备”，USB 机型选“USB”，K17/K15/K19 等串口机型选“串行端口”。
4. 程序会自动选中唯一串口（如 `USB Single Serial (COM5)`），并完成 WebHID / Web Serial 授权。

程序默认使用本地镜像（离线可用）；菜单“模式”可切换“本地页面 / 官方在线页面”。

### 数据目录

`%APPDATA%\FIIO Control Web`

包含配置、日志、窗口位置和 Chromium 缓存。卸载程序不会删除该目录；需要彻底清理时手动删除即可。

### 卸载

设置 → 应用 → 已安装的应用 → **FIIO Control Web** → 卸载；或运行安装目录下的 `Uninstall FIIO Control Web.exe`。

> 当前这台电脑上的旧版已卸载；1.0.3 需要你按上面的自定义目录流程手动安装一遍。

## 三、1.0.3 安全加固

这是本地 Electron 应用，无法做到“绝对不可破解”；1.0.3 做的是提高逆向与篡改成本，并关闭常见攻击面：

- **代码混淆**：主进程、preload、本地 HTTP/API 代理、设备权限模块共 8 个 JS 文件做语义保持混淆后再打进 `app.asar`（`tools/harden_app.js`）。
- **Electron Fuses**：关闭 `RunAsNode`、`EnableNodeCliInspectArguments`、`EnableNodeOptionsEnvironmentVariable`、`OnlyLoadAppFromAsar` 等调试/注入入口（`@electron/fuses`）。
- **ASAR 完整性**：`electron-builder` 写入 asar integrity 资源，启动时校验应用包。
- **代码签名**：安装包、便携版、主程序均使用 `FIIO Control Web Local` 证书签名；签名后校验为 Valid。
- **本地服务收口**：仅绑定 `127.0.0.1`；校验 `Host` / `Origin`，拒绝非本机来源；限制允许代理的 API 路径；拒绝路径穿越；加 CSP、`X-Frame-Options: DENY`、`nosniff`、`no-referrer` 等响应头。
- **设备权限**：WebHID 只自动授权 FIIO VID；串口只在用户通过原生选择器选中后开启 10 秒授权窗口，避免页面枚举全部 COM 口。
- **不引入远程代码**：页面资源全部来自本地镜像；未启用 `remote` 模块、未关闭 `contextIsolation`、未开启 `nodeIntegration`。

> 说明：自签名证书只在本机受信任；分发到其他电脑仍需导入 `FIIO-Control-Web-Local.cer` 才会有发布者信任。混淆和签名都不能替代官方固件/驱动的安全边界。

## 四、本次修复的关键问题

### 串口“连接失败”

页面能弹出端口选择、但 `SerialPort.open()` 报 `NetworkError`。原因是主进程的 `setDevicePermissionHandler` 对串口一律返回 `false`，Chromium 因此拒绝打开已选择的端口。

修复方式（`app/device-access.js`）：

- 用户通过 `select-serial-port` 选中端口后，开启 **10 秒**的串口授权窗口；
- 仅在该窗口内允许 `serial` 权限，避免 `navigator.serial.getPorts()` 暴露全部 COM 口、导致页面误自动连接；
- K17 实测 9600 / 57600 波特率均可打开并进入设备界面。

### K17 识别

设备 VID `0x1A86` / PID `0x55D3`（CH343 USB 串口）。1.0.3 加固版实测可进入 K17 的均衡器、配置、设备维护页面。

### 加固版启动崩溃

`tools/harden_app.js` 曾把 `smoke.js` 删除，而 `main.js` 无条件 `require('./smoke')`。1.0.3 已改为把 `smoke.js` 一并混淆保留；只有 `FIIO_SMOKE=1` 时才执行自动验证。

## 五、开发与构建

```powershell
npm install
npm start                 # 开发运行（需清空 ELECTRON_RUN_AS_NODE）
npm run smoke             # 页面/预览自检
npm run dist:nsis         # 生成安装包（输出到 dist）
npm run dist:portable     # 生成便携版
```

说明：

- 构建时如终端继承了 `ELECTRON_RUN_AS_NODE=1`，Electron 会以 Node 模式启动并报错；请先 `set ELECTRON_RUN_AS_NODE=`。
- 安装包构建输出目录不要放在中文路径下（NSIS 的 makensis 在中文输出路径下会失败）；本项目采用“先输出到 `C:\Temp\fiio-dist`，再复制到 `产出`”的方式。
- 便携版 NSIS stub 在部分超长中文路径下会报 `NSIS Error: Error writing temporary file`，优先使用安装版。
- 1.0.3 加固构建：`node tools/harden_app.js` 后执行 `npx electron-builder --config electron-builder.hardened.json --win nsis portable --publish never`，并在签名环境变量存在时才会签安装包/卸载器。

目录：

```text
app/            Electron 主进程、预加载、本地 HTTP/API 代理、设备权限
site/           官方前端镜像（离线资源）
tools/          镜像、冒烟、加固、CDP 调试脚本
build/          图标
产出/           安装包、便携版、校验值、使用说明
_check/         验证截图与日志（开发用，不随包分发）
```

## 六、信任发布者（可选，仅首次需要）

安装包使用自签名代码签名证书。若在其他电脑上希望文件属性显示 `FIIO Control Web Local` 而不是“未知发布者”，可导入随包的 `FIIO-Control-Web-Local.cer`：

```powershell
Import-Certificate -FilePath .\FIIO-Control-Web-Local.cer -CertStoreLocation Cert:\CurrentUser\TrustedPublisher
Import-Certificate -FilePath .\FIIO-Control-Web-Local.cer -CertStoreLocation Cert:\CurrentUser\Root
```

> 自签名根证书会让该证书签发的程序被本机信任，请只导入你信任的证书。卸载信任：在 `certmgr.msc` 的“受信任的根证书颁发机构 / 受信任的发布者”中删除 `FIIO Control Web Local`。

## 七、免责声明

本项目为个人学习与本地使用而制作，与飞傲（FiiO）官方无关；不修改设备固件、不上传用户数据。使用本程序造成的设备设置变化或风险由使用者自行承担。
