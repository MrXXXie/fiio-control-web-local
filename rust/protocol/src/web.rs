//! Tiny local Web UI for fiio-control-rs (std-only HTTP server).
//!
//! Serves one embedded HTML page and a small JSON API backed by `Device`.
//! Intended for local use on 127.0.0.1; no authentication, do not expose
//! beyond loopback.

use crate::device::Device;
use crate::error::{Error, Result};
use crate::protocol::{PeqBand, PeqPreset, MAX_HID_PAYLOAD};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

const INDEX_HTML: &str = include_str!("web_ui.html");

#[derive(Deserialize)]
struct SwitchBody {
    on: bool,
}

#[derive(Deserialize)]
struct GainBody {
    db: f64,
}

#[derive(Deserialize)]
struct BandsBody {
    bands: Vec<PeqBand>,
}

pub fn serve(mut dev: Device, bind: &str) -> Result<()> {
    let listener =
        TcpListener::bind(bind).map_err(|e| Error::Transport(format!("bind {bind}: {e}")))?;
    println!("FiiO Control Rust 本地控制面板: http://{bind}/");
    println!("仅监听本机/局域网；按 Ctrl+C 退出。");
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                if let Err(e) = handle(s, &mut dev) {
                    eprintln!("request error: {e}");
                }
            }
            Err(e) => eprintln!("accept error: {e}"),
        }
    }
    Ok(())
}

fn handle(mut stream: TcpStream, dev: &mut Device) -> Result<()> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    // Read headers (and possibly part of the body).
    let header_end = loop {
        match stream.read(&mut tmp) {
            Ok(0) => break None,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_crlfcrlf(&buf) {
                    break Some(pos);
                }
                if buf.len() > 64 * 1024 {
                    break None;
                }
            }
            Err(e) => return Err(Error::Transport(e.to_string())),
        }
    };
    let header_end = match header_end {
        Some(p) => p,
        None => return Ok(()),
    };
    let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(e) => return Err(Error::Transport(e.to_string())),
        }
    }
    let body = if body_start + content_length <= buf.len() {
        &buf[body_start..body_start + content_length]
    } else {
        &buf[body_start..]
    };

    route(&mut stream, dev, &method, &path, body);
    Ok(())
}

fn find_crlfcrlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn route(stream: &mut TcpStream, dev: &mut Device, method: &str, path: &str, body: &[u8]) {
    let path_only = path.split('?').next().unwrap_or(path);
    let result: Result<(u16, Value)> = match (method, path_only) {
        ("GET", "/") | ("GET", "/index.html") => {
            respond_raw(
                stream,
                "200 OK",
                "text/html; charset=utf-8",
                INDEX_HTML.as_bytes(),
            );
            return;
        }
        ("GET", "/api/info") => api_info(dev),
        ("GET", "/api/peq") => api_peq(dev),
        ("POST", "/api/peq") => api_set_bands(dev, body),
        ("POST", "/api/peq/band") => api_set_band(dev, body),
        ("POST", "/api/peq/switch") => api_switch(dev, body),
        ("POST", "/api/gain") => api_gain(dev, body),
        ("GET", "/api/presets") => api_presets(dev),
        _ => {
            if let Some(rest) = path_only.strip_prefix("/api/preset/") {
                let mut segs = rest.split('/');
                let id_str = segs.next().unwrap_or("");
                let extra = segs.next();
                let id: u16 = match id_str.parse() {
                    Ok(v) => v,
                    Err(_) => {
                        route_error(stream, 400, "invalid preset id");
                        return;
                    }
                };
                match (method, extra) {
                    ("GET", None) => api_get_preset(dev, id),
                    ("POST", None) => api_set_preset(dev, id, body),
                    ("POST", Some("reset")) => api_reset_preset(dev, id),
                    _ => Err(Error::Invalid("not found".into())),
                }
            } else {
                Err(Error::Invalid("not found".into()))
            }
        }
    };

    match result {
        Ok((status, value)) => {
            let text = serde_json::to_string(&value).unwrap_or_else(|_| "{}".into());
            respond_raw(
                stream,
                status_text(status),
                "application/json; charset=utf-8",
                text.as_bytes(),
            );
        }
        Err(e) => route_error(stream, 400, &e.to_string()),
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "200 OK",
        400 => "400 Bad Request",
        404 => "404 Not Found",
        500 => "500 Internal Server Error",
        _ => "200 OK",
    }
}

fn route_error(stream: &mut TcpStream, code: u16, msg: &str) {
    let body = json!({ "ok": false, "error": msg }).to_string();
    respond_raw(
        stream,
        status_text(code),
        "application/json; charset=utf-8",
        body.as_bytes(),
    );
}

fn respond_raw(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn parse_json<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| Error::Invalid(format!("bad JSON body: {e}")))
}

fn api_info(dev: &mut Device) -> Result<(u16, Value)> {
    let firmware = dev.firmware_version().unwrap_or_default();
    let peq_count = dev.peq_count().unwrap_or(0);
    let peq_switch = dev.get_peq_switch().unwrap_or(false);
    let global_gain = dev.get_global_gain().unwrap_or(0.0);
    let peq_pre = dev.get_peq_pre().unwrap_or(0);
    let vol_max = dev.get_vol_max().unwrap_or(0);
    let filter_mode = dev.get_filter_mode().unwrap_or(0);
    Ok((
        200,
        json!({
            "ok": true,
            "product": dev.product_name,
            "transport": dev.description(),
            "firmware": firmware,
            "peqCount": peq_count,
            "peqSwitch": peq_switch,
            "globalGain": global_gain,
            "peqPre": peq_pre,
            "volMax": vol_max,
            "filterMode": filter_mode,
        }),
    ))
}

fn api_peq(dev: &mut Device) -> Result<(u16, Value)> {
    let count = dev.peq_count().unwrap_or(0);
    let mut bands = Vec::new();
    for i in 0..count {
        if let Ok(b) = dev.get_peq_band(i) {
            bands.push(b);
        }
    }
    Ok((200, json!({ "ok": true, "bands": bands })))
}

fn api_set_bands(dev: &mut Device, body: &[u8]) -> Result<(u16, Value)> {
    let req: BandsBody = parse_json(body)?;
    for b in &req.bands {
        dev.set_peq_band(b)?;
    }
    Ok((200, json!({ "ok": true, "written": req.bands.len() })))
}

fn api_set_band(dev: &mut Device, body: &[u8]) -> Result<(u16, Value)> {
    let band: PeqBand = parse_json(body)?;
    dev.set_peq_band(&band)?;
    Ok((200, json!({ "ok": true })))
}

fn api_switch(dev: &mut Device, body: &[u8]) -> Result<(u16, Value)> {
    let req: SwitchBody = parse_json(body)?;
    dev.set_peq_switch(req.on)?;
    Ok((200, json!({ "ok": true, "peqSwitch": req.on })))
}

fn api_gain(dev: &mut Device, body: &[u8]) -> Result<(u16, Value)> {
    let req: GainBody = parse_json(body)?;
    dev.set_global_gain(req.db)?;
    Ok((200, json!({ "ok": true, "globalGain": req.db })))
}

fn api_presets(dev: &mut Device) -> Result<(u16, Value)> {
    match dev.v2_preset_list() {
        Ok(ids) => Ok((200, json!({ "ok": true, "ids": ids }))),
        Err(e) => Ok((
            200,
            json!({ "ok": true, "ids": [], "warning": e.to_string() }),
        )),
    }
}

fn api_get_preset(dev: &mut Device, id: u16) -> Result<(u16, Value)> {
    let preset = dev.v2_get_preset(id)?;
    Ok((200, json!({ "ok": true, "preset": preset })))
}

fn api_set_preset(dev: &mut Device, id: u16, body: &[u8]) -> Result<(u16, Value)> {
    let mut preset: PeqPreset = parse_json(body)?;
    preset.preset_id = id;
    dev.v2_set_preset(&preset, MAX_HID_PAYLOAD)?;
    Ok((200, json!({ "ok": true, "presetId": id })))
}

fn api_reset_preset(dev: &mut Device, id: u16) -> Result<(u16, Value)> {
    dev.v2_reset_preset(id)?;
    Ok((200, json!({ "ok": true, "reset": id })))
}
