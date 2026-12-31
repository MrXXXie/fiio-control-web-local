# FiiO Control Studio 2.4.0

面向 **FiiO K17** 的非官方 Windows x64 桌面控制台。电脑通过局域网直连 K17，使用 RS232 串口读写 PEQ。无需手机或 ADB。

[下载 2.4.0 预发行版](https://github.com/MrXXXie/fiio-control-web-local/releases/tag/v2.4.0) · [查看 Rust 源码](https://github.com/MrXXXie/fiio-control-web-local/tree/release/v2.4.0-rust/rust) · [更新记录](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.4.0/docs/release-v2.4.0.md)

## 让一副耳机模拟另一副耳机

在 **AutoEQ 调音 → 耳机模拟** 中，把正在使用的耳机选为「我的耳机」，再选择想模拟的另一款。建议两侧使用相同的测量夹具。

![HD 600 模拟 HD 650 的频响与均衡器曲线，模拟设备截图](https://raw.githubusercontent.com/MrXXXie/fiio-control-web-local/v2.4.0/docs/match-240.png)

图中用 10 段 PEQ 让 HD 600 接近 HD 650。两条曲线在 1 kHz 对齐后，均方根误差从 0.87 dB 降至 0.25 dB。这是所选测量数据的计算结果，实际听感还受佩戴、耳垫和个体差异影响。

1. 在 1–31 段之间选择段数，点击「生成模拟 EQ」。可交换两款耳机，反向计算。
2. 对比原始、目标和模拟后的曲线，检查建议前级。点「导入均衡器草稿」后仍可调整参数。
3. 需要写入时，先通过串口读取设备，确认自定义槽位，再保存并核对回读。仅预览或导入草稿不会改动设备。

**公开版曲线库**含 6,033 款耳机、8,840 个测量选项和 11 条目标模板。6,804 条测量可离线模拟。其余 2,036 个选项需点击「联网获取并模拟」，向 AutoEq 查询缺失项的型号、来源和夹具。目标模板的在线计算会发送所选参数和已导入的曲线数值，请勿提交敏感数据。

## K17 连接与调音

| 功能 | 操作 |
| --- | --- |
| 局域网控制 | 在连接设置里填入 K17 的 IP，使用 TCP 12100。可切换工作模式、直接设定音量、控制播放和切歌、查看多媒体服务。 |
| 自定义 EQ | 选择 RS232/CH343 串口，读取设备。拖动曲线控制点或下方推子，调整 P / LS / HS、频率、增益和 Q。预设名称保存在本机。 |
| 日常使用 | 可在设置里调整操作提示，使用桌面组件，或从维护页进行手动固件更新。 |

![31 段自定义 PEQ 与推子联动，模拟设备截图](https://raw.githubusercontent.com/MrXXXie/fiio-control-web-local/v2.4.0/docs/eq-240.png)

实机支持取决于固件与设备状态。本次公开构建未实测覆盖真实 PEQ 写入、本地音乐出声和非空 NAS 列表增删。

## 下载与安装

从上方发布页下载 **FIIO-Control-Studio-2.4.0-win-x64.zip** 和同名的 **.sha256** 文件。用 PowerShell 运行 `Get-FileHash .\FIIO-Control-Studio-2.4.0-win-x64.zip -Algorithm SHA256`，确认与校验文件一致再解压。已有同版本本地构建时，安装器会拒绝覆盖不同文件。

本项目发布流程在构建机器上用既有 **FIIO Control Studio Local Build** 证书签署 EXE 和 Setup.ps1，指纹 **051B1A478A06DB1900E1DBD40F3879935F9126EB**。该证书仅代表本地构建者，不是 Windows 普遍信任的商业发行证书、不是飞傲签名。本流程未请求外部可信时间戳。没有该本地信任关系的电脑可能报告签名不受信、出现 SmartScreen 提示或拒绝脚本安装。**不要降低系统安全策略，也不要导入不明证书。**

已由维护者核对签名并信任该身份的电脑可用 `powershell -NoProfile -File .\Setup.ps1 Verify` 逐项核对包内哈希和两份签名，然后运行 Install.bat 创建当前用户快捷方式。若不信任，使用公开源自行验证、构建并按自己的发布策略签名；不要用跳过签名验证作为安装方法。

## 从源码构建

- 桌面工程位于 `rust/desktop`，协议库位于 `rust/protocol`。在 Windows 使用稳定 Rust MSVC 工具链及 Windows SDK。
- `rust/desktop/packaging/Build-Public.ps1` 运行锁定依赖的 release 构建和两套测试，并重映射本机编译路径。运行 `cargo fmt --check` 检查格式。
- [数据来源与再生成](../../docs/autoeq-data.md)。产品图沿用上一版公开源码中的原创示意图。
- GitHub 上的旧版本保留。本版本不覆盖旧标签或历史分支。见 [版本记录](../../docs/release-v2.4.0.md)。
