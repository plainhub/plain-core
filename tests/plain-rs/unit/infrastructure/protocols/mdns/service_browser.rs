use super::*;
use plain_libs::protocols::mdns::{records::MdnsServiceInfo, service_response_builder};
use std::io;

#[test]
fn announcements_preserve_the_latest_spelling_for_the_same_peer() {
    let (send, received) = std::sync::mpsc::channel();
    let browser = MdnsServiceBrowser::new("local".into(), Arc::default(), move |device| {
        send.send(device).unwrap();
    });
    let query = packet_codec::build_ptr_query(PLAINAPP_SERVICE_TYPE);
    for (name, txt_name) in [
        ("Fixture", None),
        ("New Name", None),
        ("NEW NAME", None),
        ("NEW NAME", Some("New NAME")),
    ] {
        let mut service = MdnsServiceInfo {
            instance_name: name.into(),
            service_type: PLAINAPP_SERVICE_TYPE.into(),
            target_hostname: "fixture.local".into(),
            port: 8443,
            txt_records: vec!["id=fixture-peer".into(), "ra=0".into()],
            ips: vec!["192.0.2.1".into()],
        };
        if let Some(value) = txt_name {
            service.txt_records.push(format!("name={value}"));
        }
        let response = service_response_builder::build_response_if_match(&query, &service).unwrap();
        handle_packet(&browser.inner, &response.bytes, "192.0.2.1");
        let device = received.try_recv().unwrap();
        assert_eq!(device.id, "fixture-peer");
        assert_eq!(device.name, txt_name.unwrap_or(name));
    }
}

thread_local! {
    static REACHABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SENDS: std::cell::RefCell<Option<Vec<SocketAddr>>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn send(bytes: &[u8], dst: SocketAddr) -> Option<io::Result<usize>> {
    SENDS.with_borrow_mut(|sends| {
        let Some(attempts) = sends.as_mut() else {
            return host_responder::send_unicast_query(bytes, dst);
        };
        attempts.push(dst);
        Some(
            if dst.ip().to_string() == "192.0.2.10" && !REACHABLE.get() {
                Err(io::ErrorKind::HostUnreachable.into())
            } else {
                Ok(1)
            },
        )
    })
}

#[test]
fn directed_queries_back_off_only_unreachable_peers() {
    let browser = MdnsServiceBrowser::new(String::new(), Arc::default(), |_| {});
    browser.seed_known_addrs(&["192.0.2.10".into(), "192.0.2.11".into()]);
    SENDS.set(Some(Vec::new()));
    browser.send_ptr_query();
    browser.send_ptr_query();
    let attempts = SENDS.take().unwrap();
    assert_eq!(
        attempts
            .iter()
            .map(|a| a.ip().to_string())
            .collect::<Vec<_>>(),
        ["192.0.2.10", "192.0.2.11", "192.0.2.11"]
    );
}

#[test]
fn directed_queries_double_delay_cap_and_reset_on_success() {
    let browser = MdnsServiceBrowser::new(String::new(), Arc::default(), |_| {});
    browser.seed_known_addrs(&["192.0.2.10".into()]);
    SENDS.set(Some(Vec::new()));
    let mut now = Instant::now();
    for (index, seconds) in [30, 60, 120, 240, 300, 300].into_iter().enumerate() {
        dispatch_unicast_requery(&browser.inner, now);
        now += Duration::from_secs(seconds);
        dispatch_unicast_requery(&browser.inner, now - Duration::from_millis(1));
        assert_eq!(SENDS.with_borrow(|s| s.as_ref().unwrap().len()), index + 1);
    }
    REACHABLE.set(true);
    dispatch_unicast_requery(&browser.inner, now);
    REACHABLE.set(false);
    dispatch_unicast_requery(&browser.inner, now);
    dispatch_unicast_requery(&browser.inner, now + Duration::from_secs(30));
    assert_eq!(SENDS.take().unwrap().len(), 9);
}

#[test]
#[cfg(unix)]
fn directed_queries_recognize_network_errors_only() {
    for code in [libc::EHOSTDOWN, libc::EHOSTUNREACH, libc::ENETUNREACH] {
        assert!(unreachable(&io::Error::from_raw_os_error(code)));
    }
    assert!(!unreachable(&io::Error::from_raw_os_error(libc::EACCES)));
}
