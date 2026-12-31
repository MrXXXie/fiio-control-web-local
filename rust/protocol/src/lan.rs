//! K17 LAN control, FiiO Control 4.3.0 LinkTcpService / LinkCommandBuilder.
//! ASCII header, total byte count in hex. Deliberately no raw write API.
use crate::{Error, Result};
use serde::Deserialize;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    thread::sleep,
    time::{Duration, Instant},
};
pub const PORT: u16 = 12100;
pub const MODES: [&str; 8] = [
    "USB",
    "光纤",
    "同轴",
    "线路输入",
    "平衡输入",
    "蓝牙",
    "流媒体",
    "本地播放",
];
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub mode: u8,
    pub volume: u8,
    pub max: u8,
    pub muted: bool,
}
impl Status {
    pub fn name(self) -> &'static str {
        MODES
            .get(self.mode.wrapping_sub(1) as usize)
            .copied()
            .unwrap_or("未知输入")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Toggle,
    Next,
    Previous,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Read,
    Mode(u8),
    Step(i8),
    Volume(u8),
    Playback(Play),
    Track,
    Saved,
    Discover,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Service {
    #[serde(rename = "type", default)]
    pub kind: Option<u8>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub ip: Option<String>,
}
impl Service {
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            Some(1) => "NFS",
            Some(2) => "SMB",
            Some(3) => "DLNA",
            Some(4) => "WebDAV",
            _ => "未知类型",
        }
    }
}
#[derive(Debug, Clone, Deserialize)]
pub struct Track {
    pub id: Option<i64>,
    pub song_name: Option<String>,
    pub song_artist_name: Option<String>,
    pub song_album_name: Option<String>,
    pub song_file_name: Option<String>,
}
impl Track {
    pub fn can_control(&self) -> bool {
        self.id.is_some_and(|id| id > 0)
    }
    pub fn has_identity(&self) -> bool {
        self.id.is_some_and(|v| v > 0)
            || self
                .song_file_name
                .as_ref()
                .is_some_and(|v| !v.trim().is_empty())
    }
}
#[derive(Deserialize)]
struct Media {
    song: Option<Track>,
    state: Option<i64>,
}
impl Media {
    fn playing_indicator(&self) -> Option<bool> {
        self.state.map(|n| n != 0)
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    current_volume: u8,
    max_volume: u8,
    mute_mode: u8,
}
#[derive(Debug)]
pub struct Report {
    pub status: Status,
    pub track: Option<Track>,
    pub playing_indicator: Option<bool>,
    pub services: Option<Vec<Service>>,
    pub note: String,
    pub verified: bool,
}
fn require(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::Protocol(msg.into()))
    }
}
fn hex(bytes: &[u8]) -> Result<u16> {
    require(
        bytes.len() == 4 && bytes.iter().all(u8::is_ascii_hexdigit),
        "无效的十六进制字段",
    )?;
    u16::from_str_radix(std::str::from_utf8(bytes).unwrap(), 16)
        .map_err(|_| Error::Protocol("无效字段".into()))
}
fn json<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T> {
    serde_json::from_slice(data).map_err(|_| Error::Protocol("设备返回的 JSON 不符合预期".into()))
}
fn frame(stream: &mut impl Read) -> Result<(u16, Vec<u8>)> {
    let mut head = [0; 8];
    stream.read_exact(&mut head)?;
    let tag = hex(&head[..4])?;
    let size = hex(&head[4..])? as usize;
    require(size >= 8 && tag >> 12 == 10, "响应帧头无效")?;
    let mut data = vec![0; size - 8];
    stream.read_exact(&mut data)?;
    Ok((tag, data))
}
struct Session(TcpStream);
impl Session {
    fn query(&mut self, cmd: &'static [u8], tag: u16, timeout: Duration) -> Result<Vec<u8>> {
        self.0.write_all(cmd)?;
        let end = Instant::now() + timeout;
        for _ in 0..64 {
            let remaining = end
                .checked_duration_since(Instant::now())
                .ok_or(Error::Timeout)?;
            self.0
                .set_read_timeout(Some(remaining.max(Duration::from_millis(1))))?;
            let (kind, body) = frame(&mut self.0)?;
            if kind == tag {
                return Ok(body);
            }
        }
        Err(Error::Timeout)
    }
    fn status(&mut self) -> Result<Status> {
        let wait = Duration::from_secs(2);
        let m = hex(&self.query(b"0607000c0000", 0xa607, wait)?)?;
        require((1..=8).contains(&m), "当前工作模式不在 K17 已核对范围")?;
        let cfg: Settings = json(&self.query(b"05010008", 0xa501, wait)?)?;
        require(
            cfg.current_volume <= cfg.max_volume && cfg.max_volume <= 120 && cfg.mute_mode <= 1,
            "设备音量状态异常，停止操作",
        )?;
        Ok(Status {
            mode: m as u8,
            volume: cfg.current_volume,
            max: cfg.max_volume,
            muted: cfg.mute_mode != 0,
        })
    }
    fn media(&mut self) -> Result<Media> {
        let data = self.query(b"02020008", 0xa202, Duration::from_millis(1600))?;
        let mut media = json::<Media>(&data)?;
        media.song = media.song.filter(Track::has_identity);
        Ok(media)
    }
    fn open(addr: SocketAddr) -> Result<Self> {
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        s.set_write_timeout(Some(Duration::from_secs(2)))?;
        Ok(Self(s))
    }
    fn identify_and_read(&mut self) -> Result<Status> {
        let model = self.query(b"0599000c0000", 0xa599, Duration::from_secs(2))?;
        require(model == b"0302", "设备未返回 K17 型号 0302，已停止")?;
        self.status()
    }
    fn run(&mut self, op: Op, expected: Option<Status>) -> Result<Report> {
        let before = self.identify_and_read()?;
        let mut out = Report {
            status: before,
            services: None,
            track: None,
            playing_indicator: None,
            note: "已从 K17 读取".into(),
            verified: true,
        };
        match op {
            Op::Read => {}
            Op::Saved | Op::Discover => {
                let data = if op == Op::Saved {
                    self.query(b"0211000c0000", 0xa211, Duration::from_secs(3))?
                } else {
                    self.query(b"0210000c0000", 0xa210, Duration::from_secs(8))?
                };
                require(data.len() >= 4, "服务列表缺少计数")?;
                let count = hex(&data[..4])? as usize;
                let services: Vec<Service> = json(&data[4..])?;
                require(count == services.len(), "媒体服务数量不匹配")?;
                out.note = format!("收到 {} 项媒体服务", services.len());
                out.services = Some(services)
            }
            Op::Track => {
                if before.mode != 8 {
                    out.note = "已读取设备；当前不是本地播放模式".into();
                    return Ok(out);
                }
                match self.media() {
                    Ok(m) => {
                        out.playing_indicator = m.playing_indicator();
                        out.track = m.song;
                    }
                    Err(_) => {
                        out.note = "未收到有效曲目信息，请确认设备已加载音乐".into();
                        out.verified = false;
                        return Ok(out);
                    }
                }
                out.note = if out.track.is_some() {
                    "曲目信息已更新"
                } else {
                    "设备未报告当前曲目"
                }
                .into()
            }
            Op::Mode(_) | Op::Step(_) | Op::Volume(_) | Op::Playback(_) => {
                require(
                    Some(before) == expected,
                    "设备状态已改变，未写入。请重新读取",
                )?;
                let (cmd, wanted) = command(op, before)?;
                let media_before = if matches!(op, Op::Playback(_)) {
                    let m = self.media().map_err(|_| {
                        Error::Protocol("未能确认当前曲目信息，未发送播放指令".into())
                    })?;
                    require(
                        m.song.as_ref().is_some_and(Track::can_control),
                        "没有可识别的当前曲目，未发送播放指令",
                    )?;
                    if op == Op::Playback(Play::Toggle) {
                        require(m.state.is_some(), "未读取播放状态，未发送切换指令")?;
                    }
                    require(self.status()? == before, "设备状态已变化，未发送播放指令")?;
                    Some(m)
                } else {
                    None
                };
                // Exactly one SET. Never repeat a command on timeout, including toggle/skip.
                self.0
                    .write_all(cmd.as_bytes())
                    .map_err(|_| Error::Transport("发送中断，结果不确定。请先刷新".into()))?;
                sleep(Duration::from_millis(550));
                // Discard unsolicited notifications on the write connection. An independent
                // GET on a fresh session is the only source of authoritative state.
                let peer = self.0.peer_addr()?;
                let _ = self.0.shutdown(std::net::Shutdown::Both);
                sleep(Duration::from_millis(500));
                let mut check = Self::open(peer).map_err(|_| {
                    Error::Protocol("已发送，重新连接失败。请刷新，勿重复操作".into())
                })?;
                let actual = check.identify_and_read().map_err(|_| {
                    Error::Protocol("已发送，独立回读失败。请刷新，勿重复操作".into())
                })?;
                out.status = actual;
                if actual != wanted {
                    out.verified = false;
                    out.note = format!(
                        "回读与预期不同，已停止。实际输入 {}，音量 {}",
                        actual.name(),
                        actual.volume
                    );
                } else if matches!(op, Op::Playback(_)) {
                    out.verified = false;
                    if let Ok(m) = check.media() {
                        let old = media_before.as_ref().expect("playback preflight");
                        let ids = (
                            old.song.as_ref().and_then(|t| t.id).filter(|id| *id > 0),
                            m.song.as_ref().and_then(|t| t.id).filter(|id| *id > 0),
                        );
                        let observation = if op == Op::Playback(Play::Toggle) {
                            match (old.playing_indicator(), m.playing_indicator(), ids) {
                                (Some(a), Some(b), (Some(x), Some(y))) if a != b && x == y => {
                                    "同一曲目播放状态指示已切换"
                                }
                                _ => "未观察到同一曲目的播放状态切换",
                            }
                        } else {
                            match ids {
                                (Some(a), Some(b)) if a != b => "设备曲目 ID 变化",
                                _ => "未观察到明确的曲目 ID 变化",
                            }
                        };
                        out.playing_indicator = m.playing_indicator();
                        out.track = m.song;
                        out.note =
                            format!("已发送一次 · {observation}；执行结果仍待实播验证，请刷新");
                    } else {
                        out.note = "已发送一次，未收到曲目信息，无法确认执行结果".into();
                    }
                } else {
                    out.note = format!("回读一致 · {} · 音量 {}", actual.name(), actual.volume)
                }
            }
        }
        Ok(out)
    }
}
fn command(op: Op, mut want: Status) -> Result<(String, Status)> {
    let cmd = match op {
        Op::Mode(id) if (1..=8).contains(&id) && id != want.mode => {
            want.mode = id;
            format!("0657000c{id:04X}")
        }
        Op::Volume(vol) => {
            require(
                !want.muted && vol != want.volume && vol <= want.max && vol <= 120,
                "目标音量无效或已静音",
            )?;
            want.volume = vol;
            format!("0502000c{vol:04X}")
        }
        Op::Step(delta @ (-1 | 1)) => {
            let vol = want
                .volume
                .checked_add_signed(delta)
                .filter(|v| *v <= want.max && *v <= 120)
                .ok_or_else(|| Error::Invalid("已到音量边界".into()))?;
            require(!want.muted, "设备处于静音状态，停止调音")?;
            want.volume = vol;
            format!("0502000c{vol:04X}")
        }
        Op::Playback(play) if want.mode == 8 => match play {
            Play::Toggle => "0201000c0000",
            Play::Next => "0201000c0001",
            Play::Previous => "0201000c0002",
        }
        .to_string(),
        _ => return Err(Error::Invalid("不支持的操作或工作模式".into())),
    };
    Ok((cmd, want))
}
pub fn execute(ip: Ipv4Addr, op: Op, expected: Option<Status>) -> Result<Report> {
    require(
        ip.is_private() && ip.octets()[3] != 255 && ip.octets()[3] != 0,
        "请输入有效局域网 IPv4 地址",
    )?;
    let addr = SocketAddr::from((ip, PORT));
    let mut last = Error::Timeout;
    // The device can reset a second immediate connection. Retry only read-only setup.
    for i in 0..2 {
        if i > 0 {
            sleep(Duration::from_millis(650))
        }
        match Session::open(addr) {
            Ok(mut session) => {
                let result = session.run(op, expected);
                if matches!(op, Op::Read) && matches!(result, Err(Error::Transport(_))) && i == 0 {
                    last = result.unwrap_err();
                    continue;
                }
                return result;
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Shutdown, TcpListener};
    const USB: Status = Status {
        mode: 1,
        volume: 21,
        max: 70,
        muted: false,
    };
    #[test]
    fn volume_and_mode_domain_properties() {
        for vol in 0..=u8::MAX {
            for max in 0..=u8::MAX {
                for muted in [false, true] {
                    let state = Status { max, muted, ..USB };
                    let result = command(Op::Volume(vol), state);
                    assert_eq!(
                        result.is_ok(),
                        !muted && vol != state.volume && vol <= max.min(120)
                    );
                    if let Ok((bytes, next)) = result {
                        assert_eq!(
                            next,
                            Status {
                                volume: vol,
                                ..state
                            }
                        );
                        assert_eq!(bytes, format!("0502000c{vol:04X}"));
                    }
                }
            }
            for mode in 1..=8 {
                let state = Status { mode, ..USB };
                assert_eq!(
                    command(Op::Mode(vol), state).is_ok(),
                    (1..=8).contains(&vol) && vol != mode
                );
            }
        }
    }
    #[test]
    fn real_vectors() {
        assert_eq!(command(Op::Mode(8), USB).unwrap().0, "0657000c0008");
        assert_eq!(command(Op::Step(-1), USB).unwrap().0, "0502000c0014");
        assert_eq!(
            command(Op::Step(1), Status { volume: 20, ..USB })
                .unwrap()
                .0,
            "0502000c0015"
        );
        for (n, v) in [Play::Toggle, Play::Next, Play::Previous]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                command(Op::Playback(v), Status { mode: 8, ..USB })
                    .unwrap()
                    .0,
                format!("0201000c000{n}")
            )
        }
    }
    #[test]
    fn absolute_volume() {
        assert_eq!(command(Op::Volume(36), USB).unwrap().0, "0502000c0024");
        assert_eq!(command(Op::Volume(0), USB).unwrap().0, "0502000c0000");
        assert!(command(Op::Volume(71), USB).is_err());
        assert!(command(Op::Volume(21), USB).is_err());
        assert!(command(Op::Volume(22), Status { muted: true, ..USB }).is_err());
    }
    #[test]
    fn guards() {
        for op in [
            Op::Step(0),
            Op::Step(2),
            Op::Mode(0),
            Op::Mode(1),
            Op::Mode(9),
            Op::Playback(Play::Next),
        ] {
            assert!(command(op, USB).is_err())
        }
        assert!(command(Op::Step(-1), Status { volume: 0, ..USB }).is_err());
        assert!(command(Op::Step(1), Status { volume: 70, ..USB }).is_err());
        assert!(command(Op::Step(1), Status { muted: true, ..USB }).is_err());
        assert!(execute(Ipv4Addr::LOCALHOST, Op::Read, None).is_err());
    }
    #[test]
    fn split_and_join() {
        let mut wire = &b"a599000C0302a607000C0001a211000E0000[]"[..];
        assert_eq!(frame(&mut wire).unwrap(), (0xa599, b"0302".to_vec()));
        assert_eq!(frame(&mut wire).unwrap().1, b"0001");
        assert_eq!(frame(&mut wire).unwrap().1, b"0000[]");
        for bad in ["a5010007", "a50100XX", "a501000C1", "05010008"] {
            assert!(frame(&mut bad.as_bytes()).is_err())
        }
    }
    fn pair() -> (Session, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        (Session(c), s)
    }
    fn receive(s: &mut TcpStream, msg: &[u8]) {
        let mut got = vec![0; msg.len()];
        s.read_exact(&mut got).unwrap();
        assert_eq!(got, msg)
    }
    fn status(s: &mut TcpStream, mode: u8) {
        status_volume(s, mode, 21)
    }
    fn status_volume(s: &mut TcpStream, mode: u8, volume: u8) {
        receive(s, b"0607000c0000");
        s.write_all(format!("a60a000C000Ca607000C{mode:04X}").as_bytes())
            .unwrap();
        receive(s, b"05010008");
        let j = format!(r#"{{"currentVolume":{volume},"maxVolume":70,"muteMode":0}}"#);
        s.write_all(format!("a501{:04X}", 8 + j.len()).as_bytes())
            .unwrap();
        s.write_all(j.as_bytes()).unwrap()
    }
    #[test]
    fn stale_never_writes() {
        let (mut session, mut s) = pair();
        let server = std::thread::spawn(move || {
            receive(&mut s, b"0599000c0000");
            s.write_all(b"a599000C0302").unwrap();
            status(&mut s, 2);
            assert_eq!(s.read(&mut [0]).unwrap(), 0)
        });
        assert!(session.run(Op::Step(-1), Some(USB)).is_err());
        session.0.shutdown(Shutdown::Both).unwrap();
        server.join().unwrap()
    }
    #[test]
    fn absolute_volume_one_write_and_readback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut session = Session::open(listener.local_addr().unwrap()).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            identify(&mut s, 1);
            receive(&mut s, b"0502000c0024");
            let (mut check, _) = listener.accept().unwrap();
            receive(&mut check, b"0599000c0000");
            check.write_all(b"a599000C0302").unwrap();
            status_volume(&mut check, 1, 36);
            assert_eq!(s.read(&mut [0]).unwrap(), 0);
        });
        let r = session.run(Op::Volume(36), Some(USB)).unwrap();
        assert!(r.verified);
        assert_eq!(r.status.volume, 36);
        server.join().unwrap()
    }
    #[test]
    fn one_write_and_readback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut session = Session::open(listener.local_addr().unwrap()).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            receive(&mut s, b"0599000c0000");
            s.write_all(b"a599000C0302").unwrap();
            status(&mut s, 1);
            receive(&mut s, b"0657000c0008");
            s.write_all(b"a607000C0001").unwrap();
            let (mut s, _) = listener.accept().unwrap();
            receive(&mut s, b"0599000c0000");
            s.write_all(b"a599000C0302").unwrap();
            status(&mut s, 8);
        });
        let r = session.run(Op::Mode(8), Some(USB)).unwrap();
        assert!(r.verified);
        assert_eq!(r.status.mode, 8);
        server.join().unwrap()
    }

    fn reply(s: &mut TcpStream, tag: u16, payload: &str) {
        s.write_all(format!("{tag:04x}{:04x}{payload}", 8 + payload.len()).as_bytes())
            .unwrap();
    }
    fn identify(s: &mut TcpStream, mode: u8) {
        receive(s, b"0599000c0000");
        s.write_all(b"a599000C0302").unwrap();
        status(s, mode);
    }
    #[test]
    fn track_refresh_from_usb_is_read_only() {
        let (mut session, mut s) = pair();
        let server = std::thread::spawn(move || {
            identify(&mut s, 1);
            assert_eq!(s.read(&mut [0]).unwrap(), 0);
        });
        let r = session.run(Op::Track, None).unwrap();
        assert_eq!(r.status, USB);
        assert!(r.verified && r.track.is_none());
        session.0.shutdown(Shutdown::Both).unwrap();
        server.join().unwrap();
    }
    #[test]
    fn playback_without_loaded_song_never_writes() {
        let (mut session, mut s) = pair();
        let server = std::thread::spawn(move || {
            identify(&mut s, 8);
            receive(&mut s, b"02020008");
            reply(&mut s, 0xa202, r#"{"song":null,"state":0}"#);
            assert_eq!(s.read(&mut [0]).unwrap(), 0);
        });
        assert!(session
            .run(Op::Playback(Play::Next), Some(Status { mode: 8, ..USB }))
            .is_err());
        session.0.shutdown(Shutdown::Both).unwrap();
        server.join().unwrap();
    }
    #[test]
    fn playback_toggle_without_state_never_writes() {
        let (mut session, mut s) = pair();
        let server = std::thread::spawn(move || {
            identify(&mut s, 8);
            receive(&mut s, b"02020008");
            reply(
                &mut s,
                0xa202,
                r#"{"song":{"id":12,"song_name":"Fixture"}}"#,
            );
            assert_eq!(s.read(&mut [0]).unwrap(), 0);
        });
        assert!(session
            .run(Op::Playback(Play::Toggle), Some(Status { mode: 8, ..USB }))
            .is_err());
        session.0.shutdown(Shutdown::Both).unwrap();
        server.join().unwrap();
    }
    #[test]
    fn service_type_and_no_credentials_in_display_model() {
        let values: Vec<Service> = json(br#"[{"name":"test","ip":"192.168.1.10","type":2,"user":"fixture","pwd":"fixture"},{"type":4},{"type":8}]"#).unwrap();
        assert_eq!(values[0].kind_name(), "SMB");
        assert_eq!(values[1].kind_name(), "WebDAV");
        assert_eq!(values[2].kind_name(), "未知类型");
        assert!(!format!("{values:?}").contains("fixture"));
    }
    #[test]
    fn mismatch_is_unverified_and_never_retries_write() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut session = Session::open(l.local_addr().unwrap()).unwrap();
        let server = std::thread::spawn(move || {
            let (mut a, _) = l.accept().unwrap();
            identify(&mut a, 1);
            receive(&mut a, b"0502000c0014");
            let (mut b, _) = l.accept().unwrap();
            identify(&mut b, 1);
            b.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            assert_eq!(b.read(&mut [0]).unwrap(), 0);
        });
        let r = session.run(Op::Step(-1), Some(USB)).unwrap();
        assert!(!r.verified);
        assert_eq!(r.status, USB);
        server.join().unwrap();
    }
    #[test]
    fn media_indicator_and_track_identity_are_not_guessed() {
        let a: Media = json(br#"{"song":{"id":10,"song_file_name":"fixture"},"state":1}"#).unwrap();
        let b: Media = json(br#"{"song":{"id":10,"song_file_name":"fixture"},"state":2}"#).unwrap();
        assert_eq!(a.playing_indicator(), b.playing_indicator());
        assert!(a.song.as_ref().unwrap().can_control());
        let c: Media = json(br#"{"song":{"song_file_name":"fixture"},"state":0}"#).unwrap();
        assert!(!c.song.as_ref().unwrap().can_control());
        assert_ne!(a.playing_indicator(), c.playing_indicator());
    }
    #[test]
    #[ignore]
    fn k17_status_read_only() {
        let ip = std::env::var("FIIO_TEST_IP").unwrap().parse().unwrap();
        let r = execute(ip, Op::Read, None).unwrap();
        assert!(r.verified);
        println!(
            "K17 identity=0302, direct TCP status read: mode={}, volume={}/{}, muted={}",
            r.status.name(),
            r.status.volume,
            r.status.max,
            r.status.muted
        );
    }
    #[test]
    #[ignore]
    fn k17_read_only() {
        let ip = std::env::var("FIIO_TEST_IP").unwrap().parse().unwrap();
        for op in [Op::Read, Op::Saved, Op::Discover] {
            let r = execute(ip, op, None).unwrap();
            println!(
                "{op:?} {} {} / {} {}",
                r.status.name(),
                r.status.volume,
                r.status.max,
                r.note
            );
            sleep(Duration::from_millis(700));
        }
    }
}
