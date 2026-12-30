use clap::{Parser, Subcommand};
use fiio_control_rs::autoeq::{self, AutoEqRequest};
use fiio_control_rs::device::Device;
use fiio_control_rs::error::{Error, Result};
use fiio_control_rs::protocol::{self, cmd, FilterType, PeqBand, PeqPreset};
use fiio_control_rs::transport::mock::{MockTransport, DEMO_FREQS};
use std::io::{self, BufRead, Write};
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    name = "fiio-control-rs",
    version,
    about = "FiiO Control 协议 Rust 重写（K17/K19 SC/Gigawit 协议，HID + 串口）",
    allow_negative_numbers = true
)]
struct Cli {
    /// 使用内存中的模拟 SC 设备，不连接真实设备
    #[arg(long, global = true)]
    mock: bool,

    /// 传输方式：k17 (仅 info)、hid 或 serial (SC)
    #[arg(long, global = true, default_value = "hid")]
    transport: String,

    /// 串口名（如 COM5）
    #[arg(long, global = true)]
    port: Option<String>,

    /// 串口波特率（官方 Web 使用 57600）
    #[arg(long, global = true, default_value_t = 57600)]
    baud: u32,

    /// 覆盖 HID report id（默认按产品名推导）
    #[arg(long, global = true)]
    report_id: Option<u8>,

    /// HID 厂商 ID 过滤（如 0x2972）
    #[arg(long, global = true, value_parser = parse_u16_auto)]
    vid: Option<u16>,

    /// HID 产品 ID 过滤（如 0x3BC0）
    #[arg(long, global = true, value_parser = parse_u16_auto)]
    pid: Option<u16>,

    /// 响应超时（毫秒）
    #[arg(long, global = true, default_value_t = 1500)]
    timeout: u64,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// 列出 HID 设备与串口
    List,
    /// 读取固件版本、PEQ 配置、音量上限等
    Info,
    /// 读取旧版单段 PEQ（省略 band 时读取全部）
    PeqGet { band: Option<u8> },
    /// 写入一个旧版单段 PEQ
    PeqSet {
        band: u8,
        #[arg(allow_hyphen_values = true)]
        freq: f64,
        #[arg(allow_hyphen_values = true)]
        gain: f64,
        #[arg(allow_hyphen_values = true)]
        q: f64,
        #[arg(long, default_value = "peak")]
        filter: String,
    },
    /// 开关 PEQ（on/off 或 1/0）
    PeqSwitch { value: String },
    /// 设置全局增益（dB）
    GlobalGain {
        #[arg(allow_hyphen_values = true)]
        db: f64,
    },
    /// 读取 PEQ V2 预设列表
    PresetList,
    /// 读取 PEQ V2 预设参数
    PresetGet { id: u16 },
    /// 从 JSON 文件写入 PEQ V2 预设
    PresetSet { id: u16, file: String },
    /// 读取 PEQ V2 子预设
    PresetChildren { id: u16 },
    /// 设置 PEQ V2 子预设激活下标（或写入子预设列表）
    PresetSelect {
        id: u16,
        active: u8,
        /// 可选：新的子预设 id 列表，逗号分隔
        #[arg(long)]
        children: Option<String>,
    },
    /// 重置 PEQ V2 预设
    ResetPreset { id: u16 },
    /// 发送原始命令并打印响应（--hex 为负载十六进制）
    Raw {
        #[arg(long, default_value = "get")]
        head: String,
        cmd: u8,
        #[arg(long, default_value = "")]
        hex: String,
    },
    /// 模拟 SC 设备 端到端演示（不依赖硬件）
    Demo,
    /// 调用 AutoEq 生成 10 段 PEQ
    AutoEq {
        /// 耳机测量数据名（如 "Sennheiser HD 600"）
        name: String,
        /// 测量来源（如 oratory1990）
        source: String,
        /// 测量夹具（如 "GRAS 45BC-10"）
        rig: String,
        /// 目标曲线（如 "Harman over-ear 2018"）
        target: String,
        /// 可选：写入指定 PEQ V2 预设号
        #[arg(long)]
        write_preset: Option<u16>,
    },
    /// 交互式读取命令
    Repl,
    /// 启动本地 Web 控制面板（默认 http://127.0.0.1:35900/）
    Web {
        #[arg(long, default_value = "127.0.0.1:35900")]
        bind: String,
    },
}

fn parse_u16_auto(s: &str) -> std::result::Result<u16, String> {
    let t = s.trim();
    let r = if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16)
    } else {
        t.parse::<u16>()
    };
    r.map_err(|e| format!("invalid u16 `{s}`: {e}"))
}

fn parse_head(s: &str) -> std::result::Result<u8, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "get" | "g" | "bb" | "0xbb" => Ok(protocol::HEAD_GET),
        "set" | "s" | "aa" | "0xaa" => Ok(protocol::HEAD_SET),
        other => u8::from_str_radix(other.trim_start_matches("0x"), 16)
            .or_else(|_| other.parse::<u8>())
            .map_err(|e| format!("invalid head `{s}`: {e}")),
    }
}

fn parse_on_off(s: &str) -> Result<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Ok(true),
        "0" | "off" | "false" | "no" => Ok(false),
        other => Err(Error::Invalid(format!(
            "expected on/off/1/0, got `{other}`"
        ))),
    }
}

fn max_payload(cli: &Cli) -> usize {
    if cli.transport.eq_ignore_ascii_case("serial") && !cli.mock {
        protocol::MAX_SERIAL_PAYLOAD
    } else {
        protocol::MAX_HID_PAYLOAD
    }
}

fn connect(cli: &Cli) -> Result<Device> {
    if cli.mock {
        let t = MockTransport::new();
        return Ok(
            Device::new(Box::new(t), "SC Device").with_timeout(Duration::from_millis(cli.timeout))
        );
    }

    match cli.transport.to_ascii_lowercase().as_str() {
        "serial" => {
            #[cfg(feature = "serial")]
            {
                let name = cli
                    .port
                    .as_deref()
                    .ok_or_else(|| Error::Invalid("--port COMx is required for serial".into()))?;
                let t = fiio_control_rs::transport::serial::SerialTransport::open(name, cli.baud)?;
                Ok(Device::new(Box::new(t), "SC Device")
                    .with_timeout(Duration::from_millis(cli.timeout)))
            }
            #[cfg(not(feature = "serial"))]
            {
                Err(Error::Unsupported(
                    "binary was built without `serial` feature".into(),
                ))
            }
        }
        "hid" => {
            let devs = fiio_control_rs::transport::hid::list_hid()?;
            let mut filtered: Vec<_> = devs
                .into_iter()
                .filter(|d| {
                    if let Some(v) = cli.vid {
                        if d.vendor_id != v {
                            return false;
                        }
                    }
                    if let Some(p) = cli.pid {
                        if d.product_id != p {
                            return false;
                        }
                    }
                    if cli.vid.is_none() && cli.pid.is_none() {
                        protocol::matches_hid_filter(d.vendor_id, d.product_id)
                    } else {
                        true
                    }
                })
                .collect();
            filtered.retain(|d| d.input_len >= 9 && d.output_len >= 9);
            filtered.sort_by_key(|d| (d.usage_page < 0xff00, d.usage == 0, d.output_len < 64));
            if filtered.is_empty() {
                return Err(Error::NoDevice);
            }
            let info = &filtered[0];
            let rid = cli
                .report_id
                .unwrap_or_else(|| protocol::report_id_for_product(&info.product));
            let t = fiio_control_rs::transport::hid::HidTransport::open(&info.path, rid)?;
            let name = protocol::normalize_product_name(&info.product);
            Ok(Device::new(Box::new(t), name).with_timeout(Duration::from_millis(cli.timeout)))
        }
        other => Err(Error::Invalid(format!("unknown transport `{other}`"))),
    }
}

fn print_band(b: &PeqBand) {
    println!(
        "{:<3} {:>10.2} Hz {:>7.2} dB  Q {:>6.2}  {}",
        b.position, b.frequency, b.gain, b.q_value, b.filter_type
    );
}

fn print_preset(p: &PeqPreset) {
    println!(
        "预设 {}  总段数 {}  masterGain {} dB  返回 {} 段",
        p.preset_id,
        p.total_band_count,
        p.master_gain,
        p.bands.len()
    );
    println!("pos       freq        gain       Q   type");
    for b in &p.bands {
        print_band(b);
    }
}

fn cmd_list(cli: &Cli) -> Result<()> {
    println!("== HID ==");
    match fiio_control_rs::transport::hid::list_hid() {
        Ok(devs) => {
            if devs.is_empty() {
                println!("(未发现 HID 设备)");
            }
            for d in &devs {
                let mark = if protocol::matches_hid_filter(d.vendor_id, d.product_id) {
                    "FIIO?"
                } else {
                    "     "
                };
                println!(
                    "[{mark}] {}  VID=0x{:04X} PID=0x{:04X}  {}  {}",
                    d.product,
                    d.vendor_id,
                    d.product_id,
                    if d.serial.is_empty() { "-" } else { &d.serial },
                    d.path
                );
            }
        }
        Err(e) => println!("HID 枚举失败: {e}"),
    }

    #[cfg(feature = "serial")]
    {
        println!("\n== SERIAL ==");
        match fiio_control_rs::transport::serial::list_ports() {
            Ok(ports) => {
                if ports.is_empty() {
                    println!("(未发现串口)");
                }
                for (name, desc) in ports {
                    println!("{name}  {desc}");
                }
            }
            Err(e) => println!("串口枚举失败: {e}"),
        }
    }

    let _ = cli;
    Ok(())
}

fn cmd_info(dev: &mut Device) -> Result<()> {
    println!("设备: {}  传输: {}", dev.product_name, dev.description());
    println!("固件版本: {}", dev.firmware_version()?);

    match dev.peq_count() {
        Ok(v) => println!("PEQ 段数: {v}"),
        Err(e) => println!("PEQ 段数: n/a ({e})"),
    }
    match dev.get_peq_switch() {
        Ok(v) => println!("PEQ 开关: {}", if v { "on" } else { "off" }),
        Err(e) => println!("PEQ 开关: n/a ({e})"),
    }
    match dev.get_global_gain() {
        Ok(v) => println!("全局增益: {v:.1} dB"),
        Err(e) => println!("全局增益: n/a ({e})"),
    }
    match dev.get_peq_pre() {
        Ok(v) => println!("当前预设(旧): {v}"),
        Err(e) => println!("当前预设(旧): n/a ({e})"),
    }
    match dev.get_vol_max() {
        Ok(v) => println!("最大音量: {v}"),
        Err(e) => println!("最大音量: n/a ({e})"),
    }
    match dev.get_vol_output() {
        Ok(v) => println!("输出模式: {v}"),
        Err(e) => println!("输出模式: n/a ({e})"),
    }
    match dev.get_filter_mode() {
        Ok(v) => println!("滤波模式: {v}"),
        Err(e) => println!("滤波模式: n/a ({e})"),
    }
    match dev.get_balance() {
        Ok((l, r)) => println!("声道平衡: L={l} R={r}"),
        Err(e) => println!("声道平衡: n/a ({e})"),
    }
    Ok(())
}

fn cmd_peq_get(dev: &mut Device, band: Option<u8>) -> Result<()> {
    match band {
        Some(b) => {
            let band = dev.get_peq_band(b)?;
            print_band(&band);
        }
        None => {
            let count = dev.peq_count()?;
            println!("读取 {count} 段 PEQ:");
            println!("pos       freq        gain       Q   type");
            for i in 0..count {
                match dev.get_peq_band(i) {
                    Ok(b) => print_band(&b),
                    Err(e) => println!("{i:<3} <error: {e}>"),
                }
            }
        }
    }
    Ok(())
}

fn cmd_demo() -> Result<()> {
    let mut dev = Device::new(Box::new(MockTransport::new()), "FIIO K17 (mock)");
    println!("== 模拟 SC 设备：SC/Gigawit 协议端到端演示 ==");
    println!("传输: {}", dev.description());
    println!("固件: {}", dev.firmware_version()?);
    println!("PEQ 段数: {}", dev.peq_count()?);

    dev.set_global_gain(-6.5)?;
    println!("设置全局增益 -> {:.1} dB", dev.get_global_gain()?);

    let gains = [-0.8, -1.9, -2.7, -4.1, -4.7, -3.6, -3.4, -1.2, -2.0, -3.0];
    for (i, f) in DEMO_FREQS.iter().enumerate() {
        let band = PeqBand::new(i as u8, *f, gains[i], 1.41, FilterType::Peak);
        dev.set_peq_band(&band)?;
    }

    dev.set_peq_switch(true)?;
    println!(
        "PEQ 开关: {}",
        if dev.get_peq_switch()? { "on" } else { "off" }
    );
    println!("\n旧版单段读取回读:");
    println!("pos       freq        gain       Q   type");
    for i in 0..dev.peq_count()? {
        print_band(&dev.get_peq_band(i)?);
    }

    let list = dev.v2_preset_list()?;
    println!("\nPEQ V2 预设列表: {list:?}");
    let preset = dev.v2_get_preset(1)?;
    print_preset(&preset);

    let children = dev.v2_get_children(2)?;
    println!(
        "\n预设 2 子预设: total={} active={} ids={:?}",
        children.total_child_count, children.active_child_index, children.child_ids
    );

    // 修改预设 0 的一个频点并回读
    let mut p0 = dev.v2_get_preset(0)?;
    if let Some(b) = p0.bands.first_mut() {
        b.gain = 3.5;
    }
    p0.master_gain = -2.0;
    dev.v2_set_preset(&p0, protocol::MAX_HID_PAYLOAD)?;
    let p0b = dev.v2_get_preset(0)?;
    println!(
        "\n写入预设 0 后回读: masterGain={} dB, band0 gain={} dB",
        p0b.master_gain, p0b.bands[0].gain
    );

    println!("\n演示完成（没有向任何真实设备写入数据）。");
    Ok(())
}

fn read_line_preset(file: &str, id: u16) -> Result<PeqPreset> {
    let text =
        std::fs::read_to_string(file).map_err(|e| Error::Transport(format!("read {file}: {e}")))?;
    let mut preset: PeqPreset =
        serde_json::from_str(&text).map_err(|e| Error::Invalid(format!("parse {file}: {e}")))?;
    preset.preset_id = id;
    Ok(preset)
}

fn cmd_repl(cli: &Cli) -> Result<()> {
    let mut dev = connect(cli)?;
    println!("交互模式，输入 help 查看命令，quit 退出。");
    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        print!("fiio> ");
        let _ = io::stdout().flush();
        line.clear();
        if stdin.lock().read_line(&mut line)? == 0 {
            break;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        let r = match parts[0] {
            "help" | "?" => {
                println!("info | peq | band <i> <freq> <gain> <q> [type] | switch <on|off> | gain <db> | presets | preset <id> | children <id> | quit");
                Ok(())
            }
            "info" => cmd_info(&mut dev),
            "peq" => cmd_peq_get(&mut dev, None),
            "band" => {
                if parts.len() < 5 {
                    Err(Error::Invalid(
                        "usage: band <i> <freq> <gain> <q> [type]".into(),
                    ))
                } else {
                    let band = PeqBand::new(
                        parts[1]
                            .parse()
                            .map_err(|_| Error::Invalid("bad band".into()))?,
                        parts[2]
                            .parse()
                            .map_err(|_| Error::Invalid("bad freq".into()))?,
                        parts[3]
                            .parse()
                            .map_err(|_| Error::Invalid("bad gain".into()))?,
                        parts[4]
                            .parse()
                            .map_err(|_| Error::Invalid("bad q".into()))?,
                        if parts.len() > 5 {
                            parts[5].parse()?
                        } else {
                            FilterType::Peak
                        },
                    );
                    dev.set_peq_band(&band)?;
                    println!("已写入 band {}", band.position);
                    Ok(())
                }
            }
            "switch" => {
                let on = parts
                    .get(1)
                    .map(|s| parse_on_off(s))
                    .transpose()?
                    .unwrap_or(true);
                dev.set_peq_switch(on)?;
                println!("PEQ 开关 -> {}", if on { "on" } else { "off" });
                Ok(())
            }
            "gain" => {
                let db: f64 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.0);
                dev.set_global_gain(db)?;
                println!("全局增益 -> {db:.1} dB");
                Ok(())
            }
            "presets" => {
                println!("{:?}", dev.v2_preset_list()?);
                Ok(())
            }
            "preset" => {
                let id: u16 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                let p = dev.v2_get_preset(id)?;
                print_preset(&p);
                Ok(())
            }
            "children" => {
                let id: u16 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                println!("{:?}", dev.v2_get_children(id)?);
                Ok(())
            }
            "quit" | "exit" => break,
            other => Err(Error::Invalid(format!("unknown command `{other}`"))),
        };
        if let Err(e) = r {
            println!("错误: {e}");
        }
    }
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    #[cfg(feature = "serial")]
    if cli.transport == "k17" && !cli.mock {
        if !matches!(cli.command, Commands::Info) {
            return Err(Error::Invalid("K17 CLI supports read-only info".into()));
        }
        let port = cli.port.as_deref().ok_or(Error::NoDevice)?;
        let mut dev = fiio_control_rs::k17::K17(Box::new(
            fiio_control_rs::transport::serial::SerialTransport::open(port, 57600)?,
        ));
        let (id, bands) = dev.read()?;
        println!(
            "K17 {port} preset={id} bands={} first={} last={}",
            bands.len(),
            bands[0].frequency,
            bands[30].frequency
        );
        return Ok(());
    }
    match &cli.command {
        Commands::List => cmd_list(&cli),
        Commands::Demo => cmd_demo(),
        Commands::AutoEq {
            name,
            source,
            rig,
            target,
            write_preset,
        } => {
            let req = AutoEqRequest::new(name, source, rig, target);
            let resp = autoeq::equalize(&req)?;
            println!("AutoEq: {name} / {source} / {rig}");
            println!("目标: {target}");
            println!("采样率: {} Hz", resp.parametric_eq.fs);
            println!("Preamp: {:.2} dB", resp.parametric_eq.preamp);
            println!("pos       freq        gain       Q   type");
            for (i, f) in resp.parametric_eq.filters.iter().enumerate() {
                println!(
                    "{:<3} {:>10.2} Hz {:>7.2} dB  Q {:>6.2}  {}",
                    i, f.fc, f.gain, f.q, f.kind
                );
            }
            if let Some(id) = write_preset {
                let preset = resp.to_preset(*id);
                let mut dev = connect(&cli)?;
                dev.v2_set_preset(&preset, max_payload(&cli))?;
                println!("已写入 PEQ V2 预设 {id}（{} 段）。", preset.bands.len());
            }
            Ok(())
        }
        Commands::Repl => cmd_repl(&cli),
        Commands::Web { bind } => {
            let dev = connect(&cli)?;
            fiio_control_rs::web::serve(dev, bind)
        }
        _ => {
            let mut dev = connect(&cli)?;
            match &cli.command {
                Commands::Info => cmd_info(&mut dev),
                Commands::PeqGet { band } => cmd_peq_get(&mut dev, *band),
                Commands::PeqSet {
                    band,
                    freq,
                    gain,
                    q,
                    filter,
                } => {
                    let ft: FilterType = filter.parse()?;
                    let b = PeqBand::new(*band, *freq, *gain, *q, ft);
                    dev.set_peq_band(&b)?;
                    println!(
                        "已写入 band {}: {:.2} Hz {:.2} dB Q {:.2} {}",
                        b.position, b.frequency, b.gain, b.q_value, b.filter_type
                    );
                    Ok(())
                }
                Commands::PeqSwitch { value } => {
                    let on = parse_on_off(value)?;
                    dev.set_peq_switch(on)?;
                    println!("PEQ 开关 -> {}", if on { "on" } else { "off" });
                    Ok(())
                }
                Commands::GlobalGain { db } => {
                    dev.set_global_gain(*db)?;
                    println!("全局增益 -> {:.1} dB", dev.get_global_gain()?);
                    Ok(())
                }
                Commands::PresetList => {
                    let ids = dev.v2_preset_list()?;
                    println!("PEQ V2 预设列表: {ids:?}");
                    Ok(())
                }
                Commands::PresetGet { id } => {
                    let p = dev.v2_get_preset(*id)?;
                    print_preset(&p);
                    Ok(())
                }
                Commands::PresetSet { id, file } => {
                    let preset = read_line_preset(file, *id)?;
                    dev.v2_set_preset(&preset, max_payload(&cli))?;
                    println!(
                        "已写入预设 {id}（{} 段，masterGain {:.1} dB）",
                        preset.bands.len(),
                        preset.master_gain
                    );
                    Ok(())
                }
                Commands::PresetChildren { id } => {
                    let c = dev.v2_get_children(*id)?;
                    println!(
                        "预设 {} 子预设: total={} active={} ids={:?}",
                        c.preset_id, c.total_child_count, c.active_child_index, c.child_ids
                    );
                    Ok(())
                }
                Commands::PresetSelect {
                    id,
                    active,
                    children,
                } => {
                    if let Some(list) = children {
                        let ids: Result<Vec<u16>> = list
                            .split(',')
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| {
                                s.trim()
                                    .parse::<u16>()
                                    .map_err(|_| Error::Invalid(format!("bad child id `{s}`")))
                            })
                            .collect();
                        let ids = ids?;
                        dev.v2_set_children(*id, &ids, *active, max_payload(&cli))?;
                        println!("已写入预设 {id} 子预设列表 {ids:?}，active={active}");
                    } else {
                        dev.send_set(
                            cmd::PEQ_PRESET_CHILDREN,
                            &protocol::v2_set_children_active_payload(*id, *active),
                        )?;
                        println!("已设置预设 {id} activeChildIndex={active}");
                    }
                    Ok(())
                }
                Commands::ResetPreset { id } => {
                    dev.v2_reset_preset(*id)?;
                    println!("已重置预设 {id}");
                    Ok(())
                }
                Commands::Raw { head, cmd, hex } => {
                    let h = parse_head(head).map_err(Error::Invalid)?;
                    let payload = protocol::parse_hex(hex)?;
                    match dev.raw(h, *cmd, &payload, Duration::from_millis(cli.timeout))? {
                        Some(resp) => {
                            println!("响应负载 ({} bytes): {}", resp.len(), protocol::hex(&resp));
                            if let Ok(s) = std::str::from_utf8(&resp) {
                                let t = s.trim_matches(|c: char| c == '\0' || c.is_whitespace());
                                if !t.is_empty()
                                    && t.chars().all(|c| c.is_ascii_graphic() || c == ' ')
                                {
                                    println!("文本: {t}");
                                }
                            }
                        }
                        None => println!("(没有响应)"),
                    }
                    Ok(())
                }
                _ => unreachable!(),
            }
        }
    }
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("错误: {e}");
        std::process::exit(1);
    }
}
