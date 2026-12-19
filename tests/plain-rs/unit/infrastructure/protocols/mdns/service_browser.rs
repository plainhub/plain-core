use super::*;
use plain_libs::protocols::mdns::{records::MdnsServiceInfo, service_response_builder};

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
