//! K17 RS232 / Restmoment. Independent of SC and its V2 preset ids.
use crate::{
    protocol::{FilterType, PeqBand},
    transport::Transport,
    Error, Result,
};
use std::time::{Duration, Instant};
include!("k17_tables.rs");

pub const DEFAULTS: [f64; 31] = [
    20.1, 24.8, 31.3, 40.1, 49.6, 62.5, 80.3, 101., 125., 161., 202., 250., 315., 397., 500., 630.,
    794., 1000., 1260., 1590., 2000., 2520., 3170., 4000., 5040., 6350., 8000., 10100., 12500.,
    16000., 20000.,
];
pub fn flat(i: usize) -> PeqBand {
    PeqBand::new(i as u8, DEFAULTS[i], 0., 1., FilterType::Peak)
}
fn check(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::Protocol(msg.into()))
    }
}
fn checksum(body: &[u8]) -> u8 {
    body.iter().fold(0xfcu8, |a, b| a.wrapping_add(*b)) ^ 0xfa
}
fn packet(op: u8, module: u8, address: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![252, 250];
    bytes.extend(((data.len() + 4) as u16).to_le_bytes());
    bytes.extend([op, module, address]);
    bytes.extend(data);
    bytes.push(checksum(&bytes[4..]));
    bytes
}
fn nearest(values: &[f64], x: f64) -> u16 {
    values
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (**a - x).abs().total_cmp(&(**b - x).abs()))
        .unwrap()
        .0 as u16
}
fn encode(b: &PeqBand) -> Result<Vec<u8>> {
    check(
        b.position < 31
            && b.filter_type as u8 <= 2
            && (19.7..=20600.).contains(&b.frequency)
            && (-24.0..=12.).contains(&b.gain)
            && (0.4..=128.).contains(&b.q_value),
        "频率、增益、Q 或类型超出 K17 范围",
    )?;
    let q = nearest(Q, b.q_value);
    let (peak, shelf) = if b.filter_type == FilterType::Peak {
        (q, 16)
    } else {
        (16, q)
    };
    Ok([
        b.filter_type as u16,
        nearest(FREQ, b.frequency),
        ((b.gain + 24.) * 5.).round() as u16,
        peak,
        shelf,
    ]
    .into_iter()
    .flat_map(u16::to_le_bytes)
    .collect())
}
fn decode(i: usize, d: &[u8]) -> Result<PeqBand> {
    let word = |k: usize| u16::from_le_bytes([d[k], d[k + 1]]) as usize;
    check(
        word(0) <= 2
            && word(2) < FREQ.len()
            && word(4) <= 180
            && word(6) < Q.len()
            && word(8) < Q.len(),
        "K17 参数索引异常",
    )?;
    Ok(PeqBand::new(
        i as u8,
        FREQ[word(2)],
        word(4) as f64 / 5. - 24.,
        Q[word(if word(0) == 0 { 6 } else { 8 })],
        FilterType::from_u8(word(0) as u8)?,
    ))
}
pub fn normalize(bands: &[PeqBand]) -> Result<Vec<PeqBand>> {
    check((1..=31).contains(&bands.len()), "请选择 1–31 段")?;
    (0..31)
        .map(|i| {
            let mut b = bands.get(i).cloned().unwrap_or_else(|| flat(i));
            b.position = i as u8;
            decode(i, &encode(&b)?)
        })
        .collect()
}
pub struct K17(pub Box<dyn Transport>);
impl K17 {
    fn exchange(&mut self, request: Vec<u8>, size: usize) -> Result<Vec<u8>> {
        self.0.send(&request)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut buf = Vec::new();
        while buf.len() < size + 2 {
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or(Error::Timeout)?;
            if let Some(chunk) = self.0.recv(left.min(Duration::from_millis(70)))? {
                buf.extend(chunk)
            }
        }
        check(
            buf.len() == size + 2 && buf.ends_with(&[254, 187]),
            "K17 响应长度或确认码错误",
        )?;
        if size > 0 {
            check(
                buf[..2] == [252, 250]
                    && u16::from_le_bytes([buf[2], buf[3]]) as usize + 4 == size
                    && buf[4] == 160
                    && checksum(&buf[4..size - 1]) == buf[size - 1],
                "K17 帧校验失败",
            )?;
        }
        Ok(buf)
    }
    pub fn current(&mut self) -> Result<u8> {
        let v = self.exchange(packet(160, 0, 2, &[]), 10)?;
        check(v[5..7] == [0, 2] && v[7] <= 17 && v[8] == 0, "K17 预设无效")?;
        Ok(v[7])
    }
    pub fn bands(&mut self) -> Result<Vec<PeqBand>> {
        let v = self.exchange(packet(160, 0, 16, &[1, 0]), 322)?;
        check(v[5..7] == [1, 0], "K17 EQ 模块错误")?;
        v[11..321]
            .chunks_exact(10)
            .enumerate()
            .map(|(i, d)| decode(i, d))
            .collect()
    }
    pub fn read(&mut self) -> Result<(u8, Vec<PeqBand>)> {
        let id = self.current()?;
        let b = self.bands()?;
        check(self.current()? == id, "预设已切换，请重读")?;
        Ok((id, b))
    }
    pub fn select(&mut self, expected: u8, id: u8) -> Result<(u8, Vec<PeqBand>)> {
        check(
            id <= 17 && self.current()? == expected,
            "当前预设已变化，请刷新",
        )?;
        self.exchange(packet(167, 0, 2, &[id, 0]), 0)?;
        let state = self.read()?;
        check(state.0 == id, "预设切换回读不符")?;
        Ok(state)
    }
    pub fn save(
        &mut self,
        id: u8,
        bands: &[PeqBand],
        baseline: &[PeqBand],
    ) -> Result<Vec<PeqBand>> {
        let target = normalize(bands)?;
        check((7..=16).contains(&id), "仅可保存到自定义槽")?;
        let (active, old) = self.read()?;
        check(id == active && old == baseline, "设备已变化，请先刷新")?;
        for (i, b) in target.iter().enumerate() {
            if encode(b)? == encode(&old[i])? {
                continue;
            }
            check(self.current()? == id, "预设已切换，停止写入")?;
            let mut data = (i as u16).to_le_bytes().to_vec();
            data.extend(encode(b)?);
            self.exchange(packet(167, 1, 0, &data), 0)?;
            check(
                encode(&self.bands()?[i])? == encode(b)?,
                "单段回读不符，已停止",
            )?;
        }
        check(self.current()? == id, "保存前预设已切换")?;
        self.exchange(packet(167, 0, 1, &[id, 0]), 0)?;
        let (after, actual) = self.read()?;
        check(after == id && actual == target, "保存后回读不符")?;
        Ok(actual)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vectors() {
        assert_eq!(packet(160, 0, 2, &[]), [252, 250, 4, 0, 160, 0, 2, 100]);
        assert_eq!(
            packet(167, 0, 2, &[17, 0]),
            [252, 250, 6, 0, 167, 0, 2, 17, 0, 76]
        );
        assert_eq!(
            encode(&flat(0)).unwrap(),
            [0, 0, 1, 0, 120, 0, 16, 0, 16, 0]
        );
    }
    #[test]
    fn limits() {
        let b = vec![flat(0); 32];
        assert!(normalize(&b).is_err());
        assert!(normalize(&[]).is_err());
        for n in 1..=31 {
            assert_eq!(normalize(&b[..n]).unwrap().len(), 31)
        }
    }
}

#[cfg(test)]
mod simulated {
    use super::*;
    struct Dsp {
        slot: u8,
        bands: Vec<PeqBand>,
        rx: Vec<u8>,
        ignore: bool,
    }
    impl Transport for Dsp {
        fn description(&self) -> String {
            "Mock DSP".into()
        }
        fn send(&mut self, b: &[u8]) -> Result<()> {
            assert_eq!(checksum(&b[4..b.len() - 1]), b[b.len() - 1]);
            match (b[4], b[5], b[6]) {
                (160, 0, 2) => self.rx = packet(160, 0, 2, &[self.slot, 0]),
                (160, 0, 16) => {
                    let mut data = vec![0; 4];
                    for band in &self.bands {
                        data.extend(encode(band)?)
                    }
                    self.rx = packet(160, 1, 0, &data)
                }
                (167, 0, 2) => self.slot = b[7],
                (167, 1, 0) => {
                    let i = b[7] as usize;
                    if !self.ignore {
                        self.bands[i] = decode(i, &b[9..19])?
                    }
                }
                (167, 0, 1) => assert_eq!(b[7], self.slot),
                _ => panic!("unknown command"),
            }
            self.rx.extend([254, 187]);
            Ok(())
        }
        fn recv(&mut self, _: Duration) -> Result<Option<Vec<u8>>> {
            Ok(Some(self.rx.drain(..self.rx.len().min(19)).collect()))
        }
    }
    fn mock(ignore: bool) -> K17 {
        K17(Box::new(Dsp {
            slot: 17,
            bands: (0..31).map(flat).collect(),
            rx: vec![],
            ignore,
        }))
    }
    #[test]
    fn select_edit_save() {
        let mut dev = mock(false);
        let (_, mut original) = dev.select(17, 7).unwrap();
        let mut draft = original.clone();
        draft[30].gain = -2.4;
        draft[30].filter_type = FilterType::HighShelf;
        original = dev.save(7, &draft, &original).unwrap();
        assert!((original[30].gain + 2.4).abs() < 0.001);
        let saved = dev.save(7, &draft[..1], &original).unwrap();
        assert_eq!(saved[30].gain, 0.);
    }
    #[test]
    fn reject_stale_and_missing_write() {
        let mut dev = mock(true);
        let (_, original) = dev.select(17, 8).unwrap();
        let mut draft = original.clone();
        draft[1].gain = 3.;
        assert!(dev.save(8, &draft, &original).is_err());
        assert!(dev.save(7, &draft, &original).is_err());
        assert!(dev.save(8, &draft, &draft).is_err());
        assert!(dev.save(0, &draft, &original).is_err());
    }
}
