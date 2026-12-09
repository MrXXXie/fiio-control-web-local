# FiiO Control APK 对本项目的可复用性分析

分析对象：`C:\Users\15856\Downloads\FiiOControl.apk`（Android 版，约 271 MB）
分析时间：2026-12-09
分析方式：解包 `classes*.dex`、读取 Flutter AOT `lib/arm64-v8a/libapp.so` 字符串与页面资源清单；未运行 APK，未做网络抓包。

## 1. APK 结构

- Flutter 应用，核心逻辑在 `lib/arm64-v8a/libapp.so`（Dart AOT，约 18 MB）；Java/Kotlin 层主要是 Flutter 宿主与通道桥接。
- 资源中包含 K17/K15、本地播放、媒体服务、壁纸、工作模式、遥控音量等页面与图片。
- 原生通道名：`com.fiio.control/device_linked_channel`；Dart 侧有 `linkmodule`、`linker_broadcast_receiver.dart`、`link_protocol.dart`。
- 媒体/局域网接口字符串：`/wallpapers`、`/playlist/songs`、`/currentLyric`、`/favorite/...`、`/album/songs`、`/song/infos`、`/authenticate`、`/image/lock_screen/`，以及 `http://10.0.0.1:8080`。
- 音量相关：`getSetVolumeMsg`、`sendVolume`、`remote_volume_set.dart`；另有 `get:local_play`、`work_mode` 等。

## 2. 能帮到哪里

### 可以借鉴

1. **页面结构与交互**：APK 的 K17 本地控制页、媒体库、壁纸、工作模式页面可以作为 1.0.4 本地控制中心的 UI 参考。
2. **本地播放/多媒体服务**：APK 使用局域网 HTTP 媒体接口（`10.0.0.1:8080` 一类地址）和 `/authenticate` 鉴权；如果 K17 在 Wi-Fi/热点模式下暴露同样服务，理论上可另外实现一个“局域网媒体”模块。
3. **链路发现**：`linker_broadcast_receiver.dart` 与 `link_protocol.dart` 说明有 UDP 广播发现/链路协议，可用于设备发现，但需要实际抓包验证端口、报文和鉴权。

### 不能直接照搬

1. **音量**：现有 Web 版走 Web Serial；APK 里的 `sendVolume` / `remote_volume_set.dart` 更像 **Android 端遥控/蓝牙音量**通道，未发现可直接映射到 K17 CH343 串口的音量命令。不能把 APK 的 Java/Dart 调用直接移植到 Web Serial。
2. **工作模式/本地播放**：这些能力在 APK 中依赖 Android 原生链路或局域网服务，不是官方 Web 页面已有的 WebHID/Web Serial API；没有协议文档时直接发未知命令有风险。
3. **素材版权**：APK 内的图片、字体、页面素材版权归飞傲，不能直接打包进公开仓库；只能参考布局，重新实现。

## 3. 结论与建议

- **短期**：1.0.4 先做“入口 + 明确能力边界”，不伪造音量/工作模式控制；这是当前最稳妥的交付。
- **中期（需要额外验证）**：
  1. 用 Android 手机安装 APK，连接同一网络/同一 K17，抓取 `device_linked_channel` 与 UDP/HTTP 报文；
  2. 确认 K17 是否开放媒体 HTTP 服务、鉴权方式和端口；
  3. 若协议稳定，再单独实现“局域网媒体/壁纸/工作模式”模块，并与 USB 串口模块隔离。
- 在没有抓包和协议验证前，不建议把 APK 中的命令直接写进桌面端；设备写操作需要可回滚、可验证。

## 4. 当前交付状态

- 1.0.4 已实现：隐藏指定入口、自定义壁纸、K17 本地控制中心、均衡器/设置快捷入口。
- 音量、工作模式、本地播放、多媒体服务：界面有入口和说明，**未发送设备命令**。
- 1.0.4 为未签名本地构建；安装包与哈希见 `产出/`。
