# fiio-control-rs

独立 Rust 控制协议实现，供 Studio 使用。包含 SC/Gigawit HID/串口及独立 K17 Restmoment RS232 和 TCP 12100 协议。非 FiiO 官方程序。默认启用 serial 与 windows-hid 特性。

- K17 串口：K17 专用模块 k17.rs 负责 31 段读取、合法槽号与参数离散化、摘要/读回保护；旧 SC V2 接口不用于 K17。
- K17 LAN：lan.rs 使用 TCP 新连接明确验证型号（0302）、写前状态与写后独立读取。无可靠曲目标识不发送控制；无回读锁定由桌面层处理。
- AutoEQ：独立调用公开 HTTPS API；rustls/ureq，传输错误时 curl 备用，与设备网络控制无关。
- NAS 静态候选：tests/nas_candidate_offline.rs 仅编解码向量测试；不提供设备发送入口。

在此目录执行 cargo test --release --locked，默认忽略真实设备只读测试。仅指定自己拥有并授权访问的 K17 IPv4 后，从可信 LAN 使用 FIIO_TEST_IP 环境变量运行 k17_read_only（--ignored --nocapture）。CLI 的通用 SC 调试入口不属于 K17 生产控制路径；请勿将未经验证的原始命令发送至硬件。
