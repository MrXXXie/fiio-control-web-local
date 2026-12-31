## 2.4.0 · Windows x64 预发行版

**耳机模拟**支持从两款不同耳机的测量数据生成 1–31 段 PEQ。选好「我的耳机」和「模拟另一款耳机」，比较原始、目标、均衡器及模拟后的曲线，再按需导入自定义 EQ 草稿。模拟仅拟合频响，不会自动写入 K17。

![HD 600 → HD 650，模拟设备](https://raw.githubusercontent.com/MrXXXie/fiio-control-web-local/v2.4.0/docs/match-240.png)

- 调整 AutoEQ 页面布局，分开耳机模拟、目标模板与本地预设。保留 31 段曲线编辑、串口 PEQ 和电脑直连 K17 的局域网控制。
- 6,033 款耳机共 8,840 个测量选项。内置 6,804 条曲线和 11 条模板，另外 2,036 项按需联网获取。在线模板计算需连接 AutoEq。
- 曲线逐条解压，拟合时复用滤波器响应。默认渲染后端改为 Glow，源码保留 WGPU 选项。
- 修复安装脚本受本机 PowerShell 模块路径影响的问题。增加曲线边界、拟合、工作模式及音量回读测试。

## 下载与校验

请选择 **FIIO-Control-Studio-2.4.0-win-x64.zip** 和对应的 **.sha256**，GitHub 自动生成的 Source code 压缩包只含源码。核对 SHA-256 后完整解压。安装程序拒绝覆盖内容不同的同版本文件。

EXE 和 Setup.ps1 使用构建者本地证书签名，其他电脑可能不信任。请勿降低安全策略。参阅[安装和源码构建说明](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.4.0/README.md)与[曲线来源](https://github.com/MrXXXie/fiio-control-web-local/blob/v2.4.0/docs/autoeq-data.md)。

本次未实测硬件写入、真实音乐出声或 NAS 增删。旧版发布包和标签保留。
