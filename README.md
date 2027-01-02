# FiiO Control Studio 2.5.0

面向 **FiiO K17** 的非官方 Windows x64 桌面控制台。电脑通过局域网直连 K17，用 RS232 串口读写 PEQ。无需手机或 ADB。

[下载 2.5.0 预发行版](https://github.com/MrXXXie/fiio-control-web-local/releases/tag/v2.5.0) · [查看 Rust 源码](https://github.com/MrXXXie/fiio-control-web-local/tree/release/v2.5.0-rust/rust) · [更新记录](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.5.0/docs/release-v2.5.0.md)

## 对比两份 PEQ 草稿

在「均衡器 PEQ」里，A 和 B 从相同的曲线开始。先调 A，再点 B 查看原始曲线。红色实线显示当前草稿，蓝色虚线显示另一份有差异的草稿。把指针移动到曲线图空白处，可查看该频率下的增益差。

![31 段 PEQ 的 A/B 曲线、合成峰值及建议前级，模拟设备截图](https://raw.githubusercontent.com/MrXXXie/fiio-control-web-local/v2.5.0/docs/eq-250.png)

- **编辑**　拖动频点调整频率和增益。悬停在频点上滚轮调 Q，按住 Shift 可按 0.01 微调。点展开图标放大频响图。
- **撤销**　两侧各保留 64 步历史。用 Ctrl+Z 撤销，Ctrl+Y 重做。「A → B」会覆盖 B，可切到 B 撤销覆盖。
- **导出**　「复制 APO」把建议前级和滤波器参数复制为 Equalizer APO 文本。避免在电脑和 K17 上重复应用同一套 EQ。

A/B 切换只改变预览。合成峰值和建议前级按 48 kHz 估算，前级不会自动应用。需要写入时，请先读取设备并确认自定义槽位，再编辑并点击「保存到设备」。重读、重新连接或退出会清除本次草稿和历史。

## 让一副耳机模拟另一副耳机

打开「AutoEQ 调音 → 耳机模拟」，分别选择手中的耳机和想模拟的另一款耳机，尽量采用相同测量夹具。选好 1–31 段后生成曲线，检查误差，再按需导入均衡器草稿。

![HD 600 模拟 HD 650 的频响与均衡器曲线，模拟设备截图](https://raw.githubusercontent.com/MrXXXie/fiio-control-web-local/v2.5.0/docs/match-250.png)

图中用 10 段 PEQ 让 HD 600 接近 HD 650。两条曲线在 1 kHz 对齐后，频响均方根误差从 0.87 dB 降至 0.25 dB。实际听感还受佩戴、耳垫和个体差异影响。

**公开版曲线库**含 6,033 款耳机、8,840 个测量选项和 11 条目标模板。6,804 条测量可离线模拟，另外 2,036 项需点击「联网获取并模拟」向 AutoEq 查询型号、来源和夹具。目标模板的在线计算会发送所选参数和已导入的曲线数值，请勿提交敏感数据。

## 安装与源码

在发布页核对 ZIP 的 SHA-256。EXE 和安装脚本使用构建者本地证书签名，其他电脑可能不信任。请勿降低系统安全设置。参阅[安装说明、签名与构建步骤](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.5.0/README.md)。

`main` 保留 2.2.2 的源码。要构建 2.5.0，请检出 `v2.5.0` 或 `release/v2.5.0-rust`。

<details>
<summary>历史版本 2.2.2 的说明和验收记录</summary>

# FiiO Control Studio 2.2.2

**面向 FiiO K17 的非官方 Windows x64 原生控制台。** 使用 Rust + egui/eframe；局域网控制直接连接 K17，PEQ 通过独立的 RS232 USB 串口执行。无需手机、ADB、浏览器或旧版 Web 控制台。

> 2.2.2 为预发行版。核心直连控制已测试，但本地音乐实播、真实 PEQ 写入以及非空 NAS 服务器管理尚未完成实机验证。请先阅读下方限制，以免误操作设备。

## 下载与安装

- [v2.2.2 Release（Windows x64）](https://github.com/MrXXXie/fiio-control-web-local/releases/tag/v2.2.2)
- 下载 ZIP 及对应 SHA256 文件，核对 ZIP 的 SHA256；完整解压后双击 Install.bat 安装，或直接打开 FIIO-Control-Studio.exe 便携运行。
- Windows x64 建议安装 Microsoft Visual C++ 2015–2022 x64 运行库。程序为独立原生 EXE，当前未做 Authenticode 正式代码签名；请只从项目 Release 下载并检查哈希。
- Install.bat 可接受一个安装父目录参数，例如 C:\AudioTools；创建 2.2.2 独立安装目录、快捷方式、注册项。使用 Setup.ps1 Verify 可核对五个负载文件。如已安装同版本但来自不同构建，安装程序拒绝覆盖，可在其他目录便携运行。仅保留自己原有设置；首次启动如新版本配置缺失，优先复制旧 Rust 版设置。不清理其他版本、驱动和用户数据。

## 功能

| 模块 | 说明 |
|---|---|
| K17 31 段 PEQ | 通过 K17 后部 RS232 USB / CH343 串口，默认 57600。读取硬件 31 段，1–31 段有效草稿、频响曲线、量化至离散硬件参数。 |
| 预设 | 7 内置 + 10 自定义 + 关闭。名称保存在本地，不改硬件显示名称。仅在线且成功读回的自定义槽可保存修改；K17 只有一个明确写入入口。 |
| AutoEQ | 调用公开 AutoEQ HTTPS 服务生成 10 段参数，可导入草稿；不会自动写设备。注意建议前级增益及响度余量。 |
| LAN 工作模式、音量 | 在可信局域网中手动输入 K17 地址，默认 TCP 12100。型号识别、写前状态检查和独立回读。音量逐格操作，遵守上限与静音状态。 |
| 本地播放 | 读取曲目和状态；有效设备曲目标识和状态才允许相应控制。没有充分回读不视为成功，未确认写入会锁定直到刷新。 |
| 多媒体服务 | 独立区分已添加和设备发现列表，显示地址、名称与 NFS/SMB/DLNA/WebDAV 类型。添加、登录、删除、浏览入口仍关闭。 |
| 外观 | 深色原生界面，自定义背景、调节模糊和透明度。桌面组件复用直连逻辑，公开版设备图为原创简化示意。 |

## 使用流程

1. 均衡器：接好 RS232 USB，选择实际 CH343 COM 口，退出占用串口的其他控制程序，点击重读。确认型号、当前槽、读回参数之后操作。
2. 网络控制：在 K17 系统网络设置查看实际 IPv4 地址，在控制台“工作模式与播放”输入地址并点击连接并读取。公开版不会预置个人 LAN 地址。
3. 如需改变工作模式，先暂停/静音听音设备并确认切换；它可能中断声音或自动开始上次播放。只点击一次。结果不符时先核对设备，再刷新。
4. PEQ 草稿可编辑和试听曲线预览；内置/关闭状态不允许保存，需选择自定义槽并成功重读后明确确认。硬件写入可能影响音色、响度；本版仍建议先备份测试槽。
5. NAS 未通过非空服务设备验收，开发中的增删、登录、浏览协议仅离线测试，不会向设备发送候选命令。请暂时在 K17 自身界面管理媒体服务器。

## 验收状态

- **已实测的同协议引擎**：K17 串口 31 段读回、USB ↔ 本地播放切换、音量 21 → 20 → 21 且最终恢复原状，已添加及发现媒体服务列表（均为空）。
- **已验证的桌面行为**：31 → 1 → 31 段草稿、18 个预设选项、本地名称重启保留、真实 AutoEQ 10 段生成与导入、单一受保护保存入口。
- **未实测**：有曲目时的上一曲、下一曲、播放暂停；非空服务器增删、登录、浏览；K17 自定义槽参数实际写入及非 USB/本地模式写入。不能将离线向量或空响应当作成功。
- 公开包从同一协议源码重新构建，移除了个人默认地址与设备照片，未在用户实机再次安装；单独验证公开源码构建、离线测试与 ZIP/PE/哈希。实机证据对应此前同协议引擎的本地测试，不是本公开包重新实机测试的结论。

## 源码构建

Windows 需要 Rust MSVC x64 工具链及 Visual Studio C++ Build Tools / Windows SDK。

~~~powershell
cd rust/desktop
cargo build --release --locked
cargo test --release --locked
cd ../protocol
cargo test --release --locked
~~~

EXE 位于 rust/desktop/target/release/FIIO-Control-Studio.exe。用于公开分发时可执行 rust/desktop/packaging/Build-Public.ps1，重建并重映射构建路径，随后用 Build-Package.ps1 导出 ZIP；不要把个人配置或原始设备日志打包。K17 只读测试独立以 FIIO_TEST_IP 指定自己设备地址，默认 ignored；不要在不明确授权或不安全的设备上执行写入测试。

目录：rust/desktop 为原生应用及安装脚本；rust/protocol 为共享协议库、CLI 和离线测试。旧 Electron Web 版仍保留在 Git 历史和已有发布中，[旧说明](docs/legacy-web-README.md) 仅供历史参考，本次发布不依赖它。

## 免责声明与许可

独立社区项目，非 FiiO 官方软件；FiiO / K17 / AutoEQ 等名称与商标归各自权利人。代码沿用仓库 MIT 许可；公开版未包含官方 APK、固件、反编译文件、用户设备信息或官方设备营销照片。协议依据本地兼容性分析和独立测试；不同固件表现可能不同。仅在自己有权控制的设备和可信局域网使用，谨慎备份和确认硬件操作。

</details>
