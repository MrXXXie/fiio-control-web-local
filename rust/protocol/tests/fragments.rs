use fiio_control_rs::{protocol::*, transport::Transport, Device, Result};
use std::{collections::VecDeque, time::Duration};
struct Split(VecDeque<Vec<u8>>);
impl Transport for Split {
    fn description(&self) -> String {
        "split".into()
    }
    fn recv(&mut self, _: Duration) -> Result<Option<Vec<u8>>> {
        Ok(self.0.pop_front())
    }
    fn send(&mut self, data: &[u8]) -> Result<()> {
        let p = PeqPreset {
            preset_id: 2,
            master_gain: 0.,
            total_band_count: 10,
            bands: (0..10)
                .map(|i| PeqBand::new(i, 100., 1., 1., FilterType::Peak))
                .collect(),
        };
        for part in v2_set_preset_params_payloads(&p, 55)? {
            let f = build_frame(
                HEAD_GET,
                data[4],
                &part,
                u16::from_be_bytes([data[2], data[3]]),
            )?;
            self.0.extend(f.chunks(7).map(|v| v.to_vec()))
        }
        Ok(())
    }
}
#[test]
fn split_frames() {
    let mut d = Device::new(Box::new(Split(VecDeque::new())), "test");
    assert_eq!(d.v2_get_preset(2).unwrap().bands.len(), 10)
}
#[test]
fn reject_allpass() {
    assert!(v2_parse_preset_params(&[0, 2, 0, 0, 1, 0, 0, 0, 0, 100, 0, 100, 6], 2).is_err())
}
#[test]
fn sc_mock() {
    let mut dev = Device::new(
        Box::new(fiio_control_rs::transport::mock::MockTransport::new()),
        "SC Mock",
    );
    dev.set_peq_switch(true).unwrap();
    assert!(dev.get_peq_switch().unwrap());
    dev.set_global_gain(-1.5).unwrap();
    assert_eq!(dev.get_global_gain().unwrap(), -1.5);
    let mut b = dev.get_peq_band(2).unwrap();
    b.gain = 1.5;
    dev.set_peq_band(&b).unwrap();
    assert_eq!(dev.get_peq_band(2).unwrap(), b);
    let mut p = dev.v2_get_preset(2).unwrap();
    p.bands[9].gain = 3.;
    dev.v2_set_preset(&p, MAX_HID_PAYLOAD).unwrap();
    assert_eq!(dev.v2_get_preset(2).unwrap(), p);
    dev.v2_set_children(2, &[1, 3], 1, MAX_HID_PAYLOAD).unwrap();
    assert_eq!(dev.v2_get_children(2).unwrap().child_ids, vec![1, 3]);
    dev.v2_reset_preset(2).unwrap();
    assert_eq!(dev.v2_get_preset(2).unwrap().bands[9].gain, 0.);
    dev.set_vol_max(60).unwrap();
    assert_eq!(dev.get_vol_max().unwrap(), 60);
    dev.set_vol_output(1).unwrap();
    assert_eq!(dev.get_vol_output().unwrap(), 1);
    dev.set_filter_mode(2).unwrap();
    assert_eq!(dev.get_filter_mode().unwrap(), 2);
}
