use crate::protocols::mdns::records::MdnsServiceInfo;
const SERVICE_TYPE: &str = "_example._tcp.local";
use super::*;

fn service(port: u16) -> MdnsServiceInfo {
    MdnsServiceInfo {
        instance_name: "Pixel 9".to_string(),
        service_type: SERVICE_TYPE.to_string(),
        target_hostname: "p9.local".to_string(),
        port,
        txt_records: vec!["id=abc".to_string()],
        ips: vec!["192.168.123.23".to_string()],
    }
}

#[test]
fn ptr_response_carries_srv_txt_a_in_additional() {
    let query = packet_codec::build_ptr_query(SERVICE_TYPE);
    let resp = build_response_if_match(&query, &service(8443)).expect("response");
    let parsed = packet_codec::parse_response(&resp.bytes).expect("parse");
    assert_eq!(parsed.answers.len(), 1);
    assert_eq!(parsed.additional.len(), 3); // SRV + TXT + A
    let srv = parsed
        .additional
        .iter()
        .find(|r| r.record_type == TYPE_SRV)
        .unwrap();
    assert_eq!(srv.srv().unwrap().port, 8443);
    let a = parsed
        .additional
        .iter()
        .find(|r| r.record_type == TYPE_A)
        .unwrap();
    assert_eq!(a.ip().unwrap(), "192.168.123.23");
}

// ── Goodbye (RFC 6762 §8.4) ─────────────────────────────────────────────
// Sent when a published instance is replaced by one with a different
// instance FQDN (device renamed): TTL=0 makes peers drop the stale records
// at once instead of listing the old name until the 120s TTL expires.

#[test]
fn goodbye_carries_ptr_srv_txt_with_zero_ttl() {
    let parsed = packet_codec::parse_response(&build_goodbye(&service(8443))).expect("parse");
    assert!(parsed.is_response());
    let types: Vec<u16> = parsed.answers.iter().map(|r| r.record_type).collect();
    assert_eq!(types, vec![TYPE_PTR, TYPE_SRV, TYPE_TXT]);
    for record in &parsed.answers {
        assert_eq!(record.ttl, 0);
    }
    assert_eq!(
        parsed.answers[0].ptr_target().unwrap(),
        service(8443).instance_fqdn()
    );
}

#[test]
fn live_records_parse_with_the_configured_ttl() {
    let query = packet_codec::build_ptr_query(SERVICE_TYPE);
    let resp = build_response_if_match(&query, &service(8443)).expect("response");
    let parsed = packet_codec::parse_response(&resp.bytes).expect("parse");
    for record in parsed.all_records() {
        assert_eq!(record.ttl, TTL_SECONDS);
    }
}

#[test]
fn service_discovery_can_leave_hostname_records_to_bonjour() {
    let mut info = service(8443);
    info.ips.clear();
    let query = packet_codec::build_ptr_query(SERVICE_TYPE);
    let response = build_response_if_match(&query, &info).expect("service records");
    let parsed = packet_codec::parse_response(&response.bytes).expect("valid DNS");
    assert_eq!(
        parsed.answers.iter().map(|r| r.record_type).collect::<Vec<_>>(),
        [TYPE_PTR]
    );
    assert_eq!(
        parsed.additional.iter().map(|r| r.record_type).collect::<Vec<_>>(),
        [TYPE_SRV, TYPE_TXT]
    );
    for qtype in [TYPE_A, packet_codec::TYPE_AAAA, TYPE_ANY] {
        let query = packet_codec::build_query(&info.target_hostname, qtype, false);
        assert!(build_response_if_match(&query, &info).is_none());
    }
}

#[test]
fn dotted_instance_is_one_label_in_announcements_and_goodbyes() {
    let mut info = service(8443);
    info.instance_name = "Phone.2026".into();
    let query = packet_codec::build_ptr_query(SERVICE_TYPE);
    let response = build_response_if_match(&query, &info).unwrap();
    let encoded = b"\x0aPhone.2026\x08_example\x04_tcp\x05local\0";
    for kind in [TYPE_SRV, TYPE_TXT] {
        let request = packet_codec::build_instance_query(&info.instance_name, SERVICE_TYPE, kind, true);
        assert_eq!(&request[12..request.len() - 4], encoded);
        assert!(build_response_if_match(&request, &info).is_some());
    }
    for bytes in [response.bytes, build_goodbye(&info)] {
        let parsed = packet_codec::parse_response(&bytes).unwrap();
        let ptr = &parsed.answers[0];
        let target = &bytes[ptr.rdata_start..ptr.rdata_start + ptr.rdata_length];
        assert_eq!(target, encoded);
        assert_eq!(bytes.windows(encoded.len()).filter(|w| w == encoded).count(), 3);
    }
}

#[test]
fn published_alias_answers_separate_and_combined_address_questions() {
    let info = service(8443);
    let query = |kind| packet_codec::build_query(&info.target_hostname, kind, false);
    let a = query(TYPE_A);
    let v6 = query(packet_codec::TYPE_AAAA);
    let mut both = a.clone();
    both[5] = 2;
    both.extend_from_slice(&v6[12..]);
    for (packet, expected) in [(a, vec![TYPE_A]), (v6, vec![47]), (both, vec![TYPE_A, 47])] {
        let response = build_response_if_match(&packet, &info).unwrap();
        let parsed = packet_codec::parse_response(&response.bytes).unwrap();
        assert_eq!(
            parsed
                .answers
                .iter()
                .map(|r| r.record_type)
                .collect::<Vec<_>>(),
            expected
        );
        for r in parsed.answers {
            assert_eq!(r.name, info.target_hostname);
            if r.record_type == TYPE_A {
                assert_eq!(r.ip().unwrap(), info.ips[0]);
            }
        }
    }
}
