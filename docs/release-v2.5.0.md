## 2.5.0 · Windows x64 预发行版

本版为 K17 加入 **A/B 草稿对比**，同步调整设备首页、PEQ、AutoEQ 和窄窗布局。

![A/B 对比和建议前级，模拟设备截图](https://raw.githubusercontent.com/MrXXXie/fiio-control-web-local/v2.5.0/docs/eq-250.png)

- 切换 A/B 查看当前曲线与参考曲线的增益差。两侧各保留 64 步历史，可用 Ctrl+Z 撤销、Ctrl+Y 重做。切换草稿不会写入设备。
- 悬停频点后滚轮调 Q，按住 Shift 以 0.01 微调。可放大频响图，查看合成峰值、峰值频率和按 48 kHz 估算的建议前级。
- 「复制 APO」可复制带建议前级的 Equalizer APO 配置。导出不会改变系统设置。
- 公开版提供 6,033 款耳机、8,840 个测量选项和 11 条目标模板。6,804 条测量可离线模拟，其余 2,036 项按需联网获取。
- Windows 主程序增加发布者信息和 `asInvoker` 权限清单，按启动者权限运行。

## 下载与校验

下载 **FIIO-Control-Studio-2.5.0-win-x64.zip** 和对应的 **.sha256**，核对 SHA-256 后完整解压。GitHub 自动生成的 Source code 压缩包仅含源码。

EXE 和 Setup.ps1 使用 **FIIO Control Studio Local Build** 本地证书签名。其他电脑可能不信任，请勿降低安全设置。参阅[安装和源码构建说明](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.5.0/README.md)与[曲线来源](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.5.0/docs/autoeq-data.md)。

本次未实测硬件写入、真实音乐出声或 NAS 增删。旧版发布包和标签保留。
