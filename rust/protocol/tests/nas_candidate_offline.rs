//! Static official APP protocol candidates. Test-only: NO socket API and no live callers.
//! LinkCommandBuilder 0213/0214/0212, LinkAnalysisNew a213/a212. No device verdict implied.
use serde::{Deserialize, Serialize};
#[derive(Serialize)]
struct ServerRequest<'a> {
    id: u16,
    name: &'a str,
    ip: &'a str,
    user: &'a str,
    pwd: &'a str,
    #[serde(rename = "type")]
    kind: u8,
    auto_login: u8,
}
fn frame(op: u16, context: u16, body: &[u8]) -> Result<Vec<u8>, &'static str> {
    let size = 12usize.checked_add(body.len()).ok_or("length overflow")?;
    let n = u16::try_from(size).map_err(|_| "frame oversized")?;
    let mut bytes = format!("{op:04x}{n:04x}{context:04x}").into_bytes();
    bytes.extend(body);
    Ok(bytes)
}
fn connect(req: &ServerRequest) -> Result<Vec<u8>, &'static str> {
    if !matches!(req.kind, 1 | 2 | 3 | 4) || req.auto_login > 1 || req.ip.trim().is_empty() {
        return Err("invalid candidate fields");
    }
    let bytes = serde_json::to_vec(req).map_err(|_| "encode failed")?;
    frame(0x0213, 0, &bytes)
}
fn delete(id: u16) -> Result<Vec<u8>, &'static str> {
    if id == 0 {
        return Err("invalid saved-server id");
    }
    frame(0x0214, id, &[])
}
fn browse(context: u16, path: &str) -> Result<Vec<u8>, &'static str> {
    if path.contains('\0') {
        return Err("invalid path");
    }
    frame(0x0212, context, path.as_bytes())
}
fn prefix(data: &[u8]) -> Result<(u16, &[u8]), &'static str> {
    if data.len() < 4 || !data[..4].iter().all(u8::is_ascii_hexdigit) {
        return Err("bad response prefix");
    }
    Ok((
        u16::from_str_radix(
            std::str::from_utf8(&data[..4]).map_err(|_| "bad prefix")?,
            16,
        )
        .map_err(|_| "bad prefix")?,
        &data[4..],
    ))
}
#[derive(Debug, PartialEq, Eq)]
enum ConnectionNotice {
    ReportedFailure,
    ReportedConnected,
}
fn connection_notice(data: &[u8]) -> Result<ConnectionNotice, &'static str> {
    match prefix(data)?.0 {
        0 => Ok(ConnectionNotice::ReportedFailure),
        1 => Ok(ConnectionNotice::ReportedConnected),
        _ => Err("unknown connection status"),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileItem {
    file_path: String,
    file_name: String,
    is_dir: bool,
}
fn browse_response(data: &[u8]) -> Result<(u16, Vec<FileItem>), &'static str> {
    let (context, body) = prefix(data)?;
    let files = serde_json::from_slice::<Vec<FileItem>>(body).map_err(|_| "bad file list")?;
    Ok((context, files))
}
#[test]
fn connect_candidate_multibyte_and_secret_safe() {
    let r = ServerRequest {
        id: 0,
        name: "测试服务器",
        ip: "192.168.1.2",
        user: "fixture",
        pwd: "fixture",
        kind: 2,
        auto_login: 0,
    };
    let f = connect(&r).unwrap();
    assert_eq!(&f[..4], b"0213");
    assert_eq!(prefix(&f[4..]).unwrap().0 as usize, f.len());
    assert_eq!(&f[8..12], b"0000");
    let body: serde_json::Value = serde_json::from_slice(&f[12..]).unwrap();
    assert_eq!(body["type"], 2);
    assert_eq!(body["auto_login"], 0);
    assert_eq!(body["name"], "测试服务器");
    let too_long = "x".repeat(65535);
    assert!(connect(&ServerRequest {
        name: &too_long,
        ..r
    })
    .is_err());
}
#[test]
fn delete_browse_candidate_vectors() {
    assert_eq!(delete(7).unwrap(), b"0214000c0007");
    assert!(delete(0).is_err());
    assert_eq!(browse(0, "mnt/").unwrap(), b"021200100000mnt/");
    let unicode = browse(7, "音乐").unwrap();
    assert_eq!(&unicode[..12], b"021200120007");
    assert!(browse(7, "bad\0path").is_err());
}
#[test]
fn acknowledgment_never_establishes_persistence() {
    assert_eq!(
        connection_notice(b"0000").unwrap(),
        ConnectionNotice::ReportedFailure
    );
    assert_eq!(
        connection_notice(b"0001").unwrap(),
        ConnectionNotice::ReportedConnected
    );
    assert!(connection_notice(b"0002").is_err());
    assert!(connection_notice(b"").is_err());
}
#[test]
fn browse_decode_without_guessing_prefix_semantics() {
    let (context, items) =
        browse_response(br#"0007[{"filePath":"/fixture/","fileName":"fixture","isDir":true}]"#)
            .unwrap();
    assert_eq!(context, 7);
    assert_eq!(items.len(), 1);
    assert!(items[0].is_dir);
    assert_eq!(items[0].file_path, "/fixture/");
    assert_eq!(items[0].file_name, "fixture");
    assert!(browse_response(br#"0000[{"fileName":"unknown"}]"#).is_err());
}

#[test]
fn webdav_value_is_four_not_eight() {
    let req = ServerRequest {
        id: 0,
        name: "fixture",
        ip: "192.168.1.2",
        user: "",
        pwd: "",
        kind: 4,
        auto_login: 0,
    };
    assert!(connect(&req).is_ok());
    assert!(connect(&ServerRequest { kind: 8, ..req }).is_err());
}
