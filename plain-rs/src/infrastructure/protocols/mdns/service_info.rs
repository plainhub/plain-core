use plain_libs::protocols::mdns::records::MdnsServiceInfo;

pub const PLAINAPP_SERVICE_TYPE: &str = "_plainapp._tcp.local";

pub(crate) fn advertised_name<'a>(instance: &'a str, txt: &'a [String]) -> &'a str {
    txt.iter()
        .find_map(|entry| entry.strip_prefix("name="))
        .unwrap_or(instance)
}

pub fn build_service_info(
    instance_name: &str,
    hostname: &str,
    port: u16,
    id: &str,
    device_type: &str,
    version: &str,
    platform: &str,
    ips: Vec<String>,
    aware_supported: bool,
    aware_running: bool,
) -> MdnsServiceInfo {
    MdnsServiceInfo {
        instance_name: instance_name.to_string(),
        service_type: PLAINAPP_SERVICE_TYPE.to_string(),
        target_hostname: hostname.to_string(),
        port,
        txt_records: vec![
            format!("id={id}"),
            format!("name={instance_name}"),
            format!("dv={device_type}"),
            format!("ver={version}"),
            format!("pf={platform}"),
            format!("aw={}", u8::from(aware_supported)),
            format!("ar={}", u8::from(aware_running)),
        ],
        ips,
    }
}
