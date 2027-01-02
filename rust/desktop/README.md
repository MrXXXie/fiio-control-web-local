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

## K17 连接与控制

| 功能 | 操作 |
| --- | --- |
| 局域网控制 | 在「模式与播放」中填写 K17 的 IPv4 地址，通过 TCP 12100 切换工作模式、设定目标音量、控制播放和切歌、查看多媒体服务。 |
| 自定义 EQ | 选择 RS232/CH343 串口读取设备。可调 P、LS、HS 三种滤波器以及频率、增益和 Q。预设名称保存在本机。 |
| 日常使用 | 在设置中调整操作确认、音量上限和界面缩放。支持桌面组件，固件维护提供手动升级说明。 |

实机支持取决于固件与设备状态。本次公开构建未实测真实 PEQ 写入、本地音乐出声或非空 NAS 列表增删。

## 下载与安装

1. 从发布页下载 **FIIO-Control-Studio-2.5.0-win-x64.zip** 和同名的 **.sha256** 文件。在 PowerShell 运行 `Get-FileHash .\FIIO-Control-Studio-2.5.0-win-x64.zip -Algorithm SHA256`，核对摘要后完整解压。
2. EXE 和 Setup.ps1 使用 **FIIO Control Studio Local Build** 本地证书签名，指纹为 `051B1A478A06DB1900E1DBD40F3879935F9126EB`，无外部可信时间戳。信任范围限于已配置的 Windows 用户。其他电脑可能报告签名不受信、出现 SmartScreen 提示或拒绝安装。**请勿降低系统安全策略或导入不明证书。**
3. 已核实并信任发布者时，运行 `powershell -NoProfile -File .\Setup.ps1 Verify` 检查文件和签名，再运行 Install.bat 创建当前用户快捷方式。主程序声明 `asInvoker`，按启动者权限运行。安装器会拒绝覆盖内容不同的同版本文件。

## 从源码构建

检出 `v2.5.0` 或 `release/v2.5.0-rust`。在 Windows 上准备稳定 Rust MSVC 工具链和 Windows SDK，然后从仓库根目录执行以下命令。

```powershell
.\rust\desktop\packaging\Build-Public.ps1
```

脚本会重映射编译路径，检查桌面代码格式，按锁定依赖构建并测试 `rust/desktop` 和 `rust/protocol`。维护者使用 `rust/desktop/packaging/Build-Package.ps1` 生成签名 ZIP 和 SHA-256。打包需要匹配的签名私钥，仓库不含私钥。

[曲线来源与再生成](../../docs/autoeq-data.md) · [2.5.0 更新记录](../../docs/release-v2.5.0.md) · [2.4.0 更新记录](../../docs/release-v2.4.0.md)
