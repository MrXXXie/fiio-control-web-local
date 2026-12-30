//! Byte-for-byte cross-check against frames produced by the exact functions
//! from FiiO Control Web (`_check/crosscheck.js`).

use fiio_control_rs::protocol::*;

fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn frames_match_official_web_bundle() {
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (
            build_frame(HEAD_GET, cmd::PEQ_SWITCH, &[], 0).unwrap(),
            "BB 0B 00 00 1A 00 84 EE",
        ),
        (
            build_frame(HEAD_GET, cmd::PEQ_COUNT, &[], 1).unwrap(),
            "BB 0B 00 01 18 00 BE EE",
        ),
        (
            build_frame(HEAD_SET, cmd::PEQ_SWITCH, &set_peq_switch_payload(true), 2).unwrap(),
            "AA 0A 00 02 1A 01 01 81 EE",
        ),
        (
            build_frame(
                HEAD_SET,
                cmd::GLOBAL_GAIN,
                &set_global_gain_payload(-3.5).unwrap(),
                3,
            )
            .unwrap(),
            "AA 0A 00 03 17 02 FF DD 89 EE",
        ),
        (
            build_frame(
                HEAD_SET,
                cmd::PEQ_PARAMS,
                &encode_band_payload(&PeqBand::new(3, 1000.0, -4.5, 1.41, FilterType::Peak))
                    .unwrap(),
                4,
            )
            .unwrap(),
            "AA 0A 00 04 15 08 03 FF D3 03 E8 00 8D 00 41 EE",
        ),
        (
            build_frame(HEAD_GET, cmd::PEQ_PARAMS, &get_peq_params_payload(3), 5).unwrap(),
            "BB 0B 00 05 15 01 03 15 EE",
        ),
        (
            build_frame(
                HEAD_GET,
                cmd::PEQ_PRESET_PARAMS,
                &v2_get_preset_params_payload(7),
                6,
            )
            .unwrap(),
            "BB 0B 00 06 61 02 00 07 78 EE",
        ),
        (
            build_frame(HEAD_GET, cmd::PEQ_PRE_V2, &v2_get_preset_list_payload(), 8).unwrap(),
            "BB 0B 00 08 60 00 F0 EE",
        ),
        (
            build_frame(
                HEAD_SET,
                cmd::PEQ_PRE_V2,
                &v2_set_preset_list_payload(&[0, 1, 2]).unwrap(),
                9,
            )
            .unwrap(),
            "AA 0A 00 09 60 07 03 00 00 00 01 00 02 4F EE",
        ),
        (
            build_frame(
                HEAD_GET,
                cmd::PEQ_PRESET_CHILDREN,
                &v2_get_children_payload(2),
                10,
            )
            .unwrap(),
            "BB 0B 00 0A 62 02 00 02 EE EE",
        ),
        (
            build_frame(HEAD_SET, cmd::RESET_PRE, &v2_reset_preset_payload(2), 11).unwrap(),
            "AA 0A 00 0B 1B 02 00 02 32 EE",
        ),
    ];

    for (actual, expected) in cases {
        assert_eq!(to_hex(&actual), expected);
    }
}

#[test]
fn preset_v2_packet_matches_official_web_bundle() {
    let preset = PeqPreset {
        preset_id: 2,
        master_gain: -6.5,
        total_band_count: 10,
        bands: vec![
            PeqBand::new(0, 31.0, -0.8, 1.41, FilterType::Peak),
            PeqBand::new(1, 63.0, -1.9, 1.41, FilterType::Peak),
        ],
    };
    let payloads = v2_set_preset_params_payloads(&preset, MAX_HID_PAYLOAD).unwrap();
    assert_eq!(payloads.len(), 1);
    let frame = build_frame(HEAD_SET, cmd::PEQ_PRESET_PARAMS, &payloads[0], 7).unwrap();
    assert_eq!(
        to_hex(&frame),
        "AA 0A 00 07 61 15 00 02 FF BF 0A 00 FF F8 00 1F 00 8D 00 01 FF ED 00 3F 00 8D 00 D1 EE"
    );
}
