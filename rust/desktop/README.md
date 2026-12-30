# FiiO Control Studio 2.2.2 — Rust desktop

Windows x64 非官方原生桌面控制台。请见仓库根 README.md；发行 ZIP 已包含面向最终用户的完整说明。

构建：在此目录运行 cargo build --release --locked。测试：cargo test --release --locked。协议库为相邻 ../protocol；不依赖任何旧 Web 工程、ADB、用户本地路径。
包装脚本位于 packaging/，制作分发包时将 Setup.ps1、Install.bat、Uninstall.bat、根 README.md 和构建 EXE 放于同一目录，生成五个负载的 SHA256SUMS.txt。ZIP 外部另存 ZIP SHA256。

可以执行 packaging/Build-Package.ps1 -Exe <编译好的 EXE 路径> -OutputDirectory <新输出目录> 生成可校验 ZIP。脚本不执行安装。
