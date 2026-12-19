use super::*;

#[test]
fn resolved_txt_supplies_the_name_when_bonjour_keeps_the_original_case() {
    let service = ServiceName {
        name: "Phone".into(),
        service_type: SERVICE_TYPE.into(),
        domain: "local.".into(),
        interface: 1,
    };
    let resolved = ResolvedService {
        fullname: "Phone._plainapp._tcp.local.".into(),
        hostname: "fixture.local.".into(),
        port: 8443,
        txt: vec!["id=fixture".into(), "ra=0".into(), "name=PHONE".into()],
    };
    let device = found_device(&service, &resolved, vec!["192.0.2.1".into()]).unwrap();
    assert_eq!(device.name, "PHONE");
}
